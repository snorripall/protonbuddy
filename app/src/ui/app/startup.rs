use super::AppView;
use gpui::{App, AssetSource, SharedString, prelude::*, px};
use gpui_component::Root;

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

pub fn run() {
    protonbuddy_lib::logging::init();

    gpui::Application::new()
        .with_assets(FsAssets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);

            let bounds = gpui::Bounds::centered(None, gpui::size(px(1000.0), px(700.0)), cx);
            if let Err(error) = cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |window, cx| {
                    // `DEV - ` matches niri window-rule → automation workspace,
                    // open-focused false (agent GUI without stealing focus).
                    let title = if std::env::var_os("AUTOMATION_AGENT").is_some() {
                        "DEV - Proton Buddy"
                    } else {
                        "Proton Buddy"
                    };
                    window.set_window_title(title);
                    let view = cx.new(|cx| AppView::new(window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            ) {
                tracing::error!(%error, "Could not open application window");
                cx.quit();
                return;
            }

            // Agents set AUTOMATION_AGENT=1; do not activate/steal focus.
            if std::env::var_os("AUTOMATION_AGENT").is_none() {
                cx.activate(true);
            }
        });
}
