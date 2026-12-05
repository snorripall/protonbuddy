use super::AppView;
use gpui::{App, AssetSource, SharedString, WindowHandle, prelude::*, px};
use gpui_component::Root;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Embedded card action icons and filesystem-backed cached cover art.
struct FsAssets;

impl AssetSource for FsAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        match path {
            "icons/play.svg" => {
                return Ok(Some(include_bytes!("../assets/play.svg").as_slice().into()));
            }
            "icons/settings-2.svg" => {
                return Ok(Some(
                    include_bytes!("../assets/settings-2.svg").as_slice().into(),
                ));
            }
            "icons/logo-heart.svg" => {
                return Ok(Some(
                    include_bytes!("../assets/logo-heart.svg").as_slice().into(),
                ));
            }
            _ => {}
        }
        std::fs::read(path)
            .map(Into::into)
            .map_err(Into::into)
            .map(Some)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(std::fs::read_dir(path)?
            .filter_map(|entry| {
                Some(SharedString::from(
                    entry.ok()?.path().to_string_lossy().into_owned(),
                ))
            })
            .collect::<Vec<_>>())
    }
}

fn automation_agent() -> bool {
    std::env::var_os("AUTOMATION_AGENT").is_some()
}

fn window_title() -> &'static str {
    // `DEV - ` matches niri window-rule → automation workspace,
    // open-focused false (agent GUI without stealing focus).
    if automation_agent() {
        "DEV - Proton Buddy"
    } else {
        "Proton Buddy"
    }
}

/// Blade on NVIDIA+niri goes `OUT_OF_DATE` after the first configure and after
/// workspace moves. gpui 0.2 only rebuilds the swapchain on a compositor-driven
/// size change; same-size configures are ignored, and a client-only `resize`
/// desyncs Blade from the Wayland buffer (OOD flood + dead input while the last
/// frame still paints). See niri#2335 / zed#44814.
///
/// Durable app-side fix: replace the window with a fresh one (open first, then
/// close the old handle) so we never hit WaylandClient's "last window → stop
/// event loop" path, and the new surface gets a clean swapchain.
static REPLACING_WINDOW: AtomicBool = AtomicBool::new(false);

fn open_main_window(cx: &mut App) -> anyhow::Result<WindowHandle<Root>> {
    let bounds = gpui::Bounds::centered(None, gpui::size(px(1000.0), px(700.0)), cx);
    let agent = automation_agent();
    cx.open_window(
        gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            focus: !agent,
            app_id: Some("app.protonbuddy.ProtonBuddy".into()),
            ..Default::default()
        },
        |window, cx| {
            window.set_window_title(window_title());
            let view = cx.new(|cx| AppView::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        },
    )
}

fn replace_main_window(cx: &mut App, old: WindowHandle<Root>) {
    if REPLACING_WINDOW.swap(true, Ordering::SeqCst) {
        return;
    }
    let new_handle = match open_main_window(cx) {
        Ok(handle) => handle,
        Err(error) => {
            tracing::error!(%error, "Could not recreate application window");
            REPLACING_WINDOW.store(false, Ordering::SeqCst);
            return;
        }
    };
    watch_activation_for_recovery(cx, new_handle);
    // Defer closing the stale window so its Wayland surface is fully replaced
    // in the client map before teardown (avoids last-window event-loop stop).
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(100))
            .await;
        let _ = old.update(cx, |_root, window, _cx| {
            window.remove_window();
        });
        REPLACING_WINDOW.store(false, Ordering::SeqCst);
        tracing::info!("Replaced GPUI window to recover Wayland/Blade surface");
    })
    .detach();
}

fn watch_activation_for_recovery(cx: &mut App, handle: WindowHandle<Root>) {
    // Window replace resets in-window UI state; only do it for agent sessions
    // that move windows between niri workspaces without a user resize.
    if !automation_agent() {
        return;
    }
    cx.spawn(async move |cx| {
        let mut was_active = false;
        // Ignore the first activation edge right after open/replace.
        let mut armed = false;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let active = match handle.update(cx, |_root, window, _cx| window.is_window_active()) {
                Ok(active) => active,
                Err(_) => break,
            };
            if !armed {
                // Arm after the window has been inactive once (typical after a
                // niri move onto another workspace without focus).
                if !active {
                    armed = true;
                }
                was_active = active;
                continue;
            }
            if active && !was_active {
                tracing::warn!(
                    "Window activated after inactivity; replacing to recover Blade surface"
                );
                let _ = cx.update(|cx| replace_main_window(cx, handle));
                break;
            }
            was_active = active;
        }
    })
    .detach();
}

fn install_main_window(cx: &mut App) {
    match open_main_window(cx) {
        Ok(handle) => watch_activation_for_recovery(cx, handle),
        Err(error) => {
            tracing::error!(%error, "Could not open application window");
            cx.quit();
        }
    }
}

pub fn run() {
    protonbuddy_lib::logging::init();

    gpui::Application::new()
        .with_assets(FsAssets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);

            install_main_window(cx);

            // If the platform destroys the window (and we weren't mid-replace),
            // recreate under automation so agents do not keep a dead process.
            if automation_agent() {
                cx.on_window_closed(|cx| {
                    if REPLACING_WINDOW.load(Ordering::SeqCst) {
                        return;
                    }
                    if cx.windows().is_empty() {
                        tracing::warn!(
                            "Main window closed unexpectedly; recreating to recover input"
                        );
                        // Open immediately while the event loop is still alive.
                        install_main_window(cx);
                    }
                })
                .detach();
            }

            if !automation_agent() {
                cx.activate(true);
            }
        });
}
