use crate::ui::state::{PerformanceStore, SystemInfoSnapshot, SystemInfoStore};
use gpui::{Context, Entity, FontWeight, Render, Subscription, Window, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputEvent, InputState},
    slider::{Slider, SliderEvent, SliderState},
    switch::Switch,
    v_flex,
};
use protonbuddy_lib::commands::{
    check_launch_options_conflict, cli_optimize_game, publish_launch_options_to_steam,
};
use protonbuddy_lib::compat_facts::{CompatWarning, Relation};
use protonbuddy_lib::models::{
    EnvVarEntry, Game, GameConfiguration, GameConfigurationToggles, LaunchOptionsConflict,
    SystemInfo,
};
#[cfg(feature = "telemetry")]
use protonbuddy_lib::telemetry;
use protonbuddy_lib::{compat_facts, params, system};

mod bottom_panels;
mod command;

/// Emitted when the view wants to return to the games list
/// (Back button clicked or a save completed successfully).
pub struct NavigateBack;

/// The six launch-option toggles, mirroring `toggleConfigs` in GameEdit.vue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleKey {
    GameMode,
    AsyncCompute,
    DisableEsync,
    ForceVulkan,
    ForceOpengl,
    NvidiaApi,
}

struct ToggleSpec {
    key: ToggleKey,
    title: &'static str,
    description: &'static str,
    launch_option: &'static str,
    /// Requires the gamemode daemon to be available on this system.
    requires_gamemode: bool,
}

const BOOSTER_SPECS: &[ToggleSpec] = &[
    ToggleSpec {
        key: ToggleKey::GameMode,
        title: "GameMode",
        description: "Activates GameMode daemon for CPU/GPU optimization and reduced latency",
        launch_option: "gamemoderun %command%",
        requires_gamemode: true,
    },
    ToggleSpec {
        key: ToggleKey::AsyncCompute,
        title: "Async Compute",
        description: "Enables asynchronous shader compilation for improved performance",
        launch_option: "DXVK_ASYNC=1 %command%",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::DisableEsync,
        title: "Disable ESYNC",
        description: "Disables experimental synchronization for better compatibility",
        launch_option: "PROTON_NO_ESYNC=1 %command%",
        requires_gamemode: false,
    },
];

const GRAPHICS_SPECS: &[ToggleSpec] = &[
    ToggleSpec {
        key: ToggleKey::ForceVulkan,
        title: "Force Vulkan",
        description: "Forces the game to use Vulkan graphics API",
        launch_option: "PROTON_USE_WINED3D=0 %command%",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::ForceOpengl,
        title: "Force OpenGL",
        description: "Forces Proton to use OpenGL instead of Vulkan for compatibility",
        launch_option: "PROTON_USE_WINED3D=1 %command%",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::NvidiaApi,
        title: "NVIDIA API Support",
        description: "Enables NVIDIA-specific features like DLSS and RTX",
        launch_option: "PROTON_ENABLE_NVAPI=1 %command%",
        requires_gamemode: false,
    },
];

/// Preset components owned by toggles; skipped when parsing custom options.
const PRESET_ENV_VARS: &[&str] = &[
    "DXVK_ASYNC=1",
    "PROTON_NO_ESYNC=1",
    "PROTON_USE_WINED3D=0",
    "PROTON_USE_WINED3D=1",
    "PROTON_ENABLE_NVAPI=1",
];
const PRESET_WRAPPERS: &[&str] = &["gamemoderun"];
const VRAM_STEP_MB: u16 = 512;

fn vram_slider_state(max_mb: u32) -> SliderState {
    SliderState::new()
        .min(0.)
        .max(max_mb.div_ceil(u32::from(VRAM_STEP_MB)).max(1) as f32)
        .step(1.)
}

fn vram_slider_value(mb: u32, max_mb: u32) -> f32 {
    if mb >= max_mb {
        max_mb.div_ceil(u32::from(VRAM_STEP_MB)) as f32
    } else {
        mb as f32 / f32::from(VRAM_STEP_MB)
    }
}

fn vram_slider_limit(value: f32, max_mb: u32) -> Option<u32> {
    (0..=max_mb.div_ceil(u32::from(VRAM_STEP_MB)))
        .find(|step| (*step as f32 - value).abs() < f32::EPSILON)
        .map(|step| step.saturating_mul(u32::from(VRAM_STEP_MB)).min(max_mb))
}

fn toggle_value(toggles: &GameConfigurationToggles, key: ToggleKey) -> bool {
    match key {
        ToggleKey::GameMode => toggles.game_mode,
        ToggleKey::AsyncCompute => toggles.async_compute,
        ToggleKey::DisableEsync => toggles.disable_esync,
        ToggleKey::ForceVulkan => toggles.force_vulkan,
        ToggleKey::ForceOpengl => toggles.force_opengl,
        ToggleKey::NvidiaApi => toggles.nvidia_api,
    }
}

/// Apply a toggle change, enforcing mutual exclusivity of Force Vulkan and
/// Force OpenGL (mirrors `handleToggle` in GameEdit.vue).
pub fn apply_toggle(toggles: &mut GameConfigurationToggles, key: ToggleKey, value: bool) {
    match key {
        ToggleKey::GameMode => toggles.game_mode = value,
        ToggleKey::AsyncCompute => toggles.async_compute = value,
        ToggleKey::DisableEsync => toggles.disable_esync = value,
        ToggleKey::ForceVulkan => toggles.force_vulkan = value,
        ToggleKey::ForceOpengl => toggles.force_opengl = value,
        ToggleKey::NvidiaApi => toggles.nvidia_api = value,
    }
    if value {
        match key {
            ToggleKey::ForceVulkan => toggles.force_opengl = false,
            ToggleKey::ForceOpengl => toggles.force_vulkan = false,
            _ => {}
        }
    }
}

/// Compose a Steam launch-options string from toggles and custom options.
/// Order: ENV_VARS -> WRAPPERS -> %command% -> ARGS (mirrors GameEdit.vue).
pub fn compose_launch_options(
    toggles: &GameConfigurationToggles,
    env_vars: &[EnvVarEntry],
    wrappers: &[String],
    args: &[String],
) -> String {
    let mut parts: Vec<String> = Vec::new();

    // 1. Environment variables from toggles
    if toggles.async_compute {
        parts.push("DXVK_ASYNC=1".to_string());
    }
    if toggles.disable_esync {
        parts.push("PROTON_NO_ESYNC=1".to_string());
    }
    if toggles.force_vulkan {
        parts.push("PROTON_USE_WINED3D=0".to_string());
    }
    if toggles.force_opengl {
        parts.push("PROTON_USE_WINED3D=1".to_string());
    }
    if toggles.nvidia_api {
        parts.push("PROTON_ENABLE_NVAPI=1".to_string());
    }

    // 1b. Custom environment variables
    for env in env_vars {
        parts.push(format!("{}={}", env.key, env.value));
    }

    // 2. Wrappers from toggles
    if toggles.game_mode {
        parts.push("gamemoderun".to_string());
    }

    // 2b. Custom wrappers
    for wrapper in wrappers {
        parts.push(wrapper.clone());
    }

    // 3. %command% placeholder
    parts.push("%command%".to_string());

    // 4. Application arguments
    for arg in args {
        parts.push(arg.clone());
    }

    parts.join(" ")
}

/// Parse a Steam launch-options string into toggles and custom options
/// (mirrors `parseLaunchOptions` in GameEdit.vue). Without a %command%
/// placeholder only the toggles are recovered.
pub fn parse_launch_options(
    options: &str,
) -> (
    GameConfigurationToggles,
    Vec<EnvVarEntry>,
    Vec<String>,
    Vec<String>,
) {
    let toggles = GameConfigurationToggles {
        game_mode: options.contains("gamemoderun"),
        async_compute: options.contains("DXVK_ASYNC=1"),
        disable_esync: options.contains("PROTON_NO_ESYNC=1"),
        force_vulkan: options.contains("PROTON_USE_WINED3D=0"),
        force_opengl: options.contains("PROTON_USE_WINED3D=1"),
        nvidia_api: options.contains("PROTON_ENABLE_NVAPI=1"),
    };

    let mut env_vars = Vec::new();
    let mut wrappers = Vec::new();
    let mut args = Vec::new();

    // Split by %command% to separate before/after
    let Some(command_index) = options.find("%command%") else {
        return (toggles, env_vars, wrappers, args);
    };

    let before_command = options[..command_index].trim();
    let after_command = options[command_index + "%command%".len()..].trim();

    // Before %command%: env vars and wrappers
    for part in params::launch_option_tokens(before_command) {
        if part.contains('=') {
            // It's an env var; skip preset env vars
            if !PRESET_ENV_VARS.contains(&part) {
                let (key, value) = part.split_once('=').unwrap_or((part, ""));
                env_vars.push(EnvVarEntry {
                    key: key.to_string(),
                    value: value.to_string(),
                });
            }
        } else if !PRESET_WRAPPERS.contains(&part) {
            // It's a wrapper; skip preset wrappers
            wrappers.push(part.to_string());
        }
    }

    // After %command%: application arguments
    if !after_command.is_empty() {
        args.extend(
            params::launch_option_tokens(after_command)
                .into_iter()
                .map(str::to_string),
        );
    }

    (toggles, env_vars, wrappers, args)
}

/// Result of the blocking load flow (scan + conflict check + config load).
enum LoadOutcome {
    Conflict {
        game_name: String,
        conflict: LaunchOptionsConflict,
    },
    Ready {
        game_name: String,
        config: Option<GameConfiguration>,
        steam_options: String,
    },
}

/// Blocking load: conflict check + config load, using the game already
/// scanned by the games list. Avoids rescanning the Steam library when
/// opening the edit view.
fn load_game(game: Game) -> Result<LoadOutcome, String> {
    let steam_options = game.launch_options.clone().unwrap_or_default();
    let game_name = game.name.clone();
    let game_id = game.id.clone();

    let conflict = check_launch_options_conflict(&game_id, &steam_options)?;
    if conflict.has_conflict {
        return Ok(LoadOutcome::Conflict {
            game_name,
            conflict,
        });
    }

    // A config load error falls back to parsing the Steam launch options
    // (migration path), mirroring `loadConfiguration` in GameEdit.vue.
    let config = PerformanceStore::load_config(&game_id).ok().flatten();
    Ok(LoadOutcome::Ready {
        game_name,
        config,
        steam_options,
    })
}

fn conflict_option_block(
    title: &'static str,
    options: String,
    hint: &'static str,
    cx: &gpui::App,
) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap_2()
        .p_3()
        .border_1()
        .border_color(theme.border)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(
            div()
                .p_2()
                .bg(theme.muted)
                .text_sm()
                .font_family(theme.mono_font_family.clone())
                .child(if options.is_empty() {
                    "(empty)".to_string()
                } else {
                    options
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(hint),
        )
}

pub struct GameEditView {
    pub game_id: String,
    game_name: Option<String>,
    dlss_panel: Entity<crate::ui::dlss_panel::DlssPanel>,
    loading: bool,
    saving: bool,
    optimizing: bool,
    error: Option<String>,
    optimize_result: Option<String>,
    /// Local compat-fact notes for this machine + current launch config.
    compat_notes: Vec<CompatWarning>,
    /// Composed launch line last used to compute `compat_notes` (skip redundant work).
    compat_notes_for: Option<String>,
    toggles: GameConfigurationToggles,
    custom_env_vars: Vec<EnvVarEntry>,
    custom_wrappers: Vec<String>,
    custom_args: Vec<String>,
    vram_slider: Entity<SliderState>,
    vram_slider_width: gpui::Pixels,
    _vram_subscription: Subscription,
    vram_max_mb: Option<u32>,
    system_info: SystemInfoSnapshot,
    system_info_full: SystemInfo,
    pending_conflict: Option<LaunchOptionsConflict>,
    bottom: bottom_panels::BottomPanels,
    _subscriptions: Vec<Subscription>,
}

impl GameEditView {
    pub fn new(
        game: Game,
        games_store: Entity<crate::ui::state::GamesStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let dlss_panel = cx.new(|cx| crate::ui::dlss_panel::DlssPanel::new(game.clone(), cx));
        let dlss_subscription = cx.subscribe(
            &dlss_panel,
            |_, _, event: &crate::ui::dlss_panel::DlssUpdated, cx| {
                cx.emit(event.clone());
            },
        );
        let dlss_observation = cx.observe(&dlss_panel, |_, _, cx| cx.notify());
        let games_subscription = cx.observe(&games_store, |view, store, cx| {
            let info = store
                .read(cx)
                .games()
                .and_then(|games| games.iter().find(|game| game.id == view.game_id))
                .and_then(|game| game.dlss.clone());
            if let Some(info) = info {
                view.dlss_panel
                    .update(cx, |panel, cx| panel.sync_saved_settings(&info, cx));
            }
        });
        let vram_slider = cx.new(|_| vram_slider_state(0));
        let vram_subscription = cx.subscribe(&vram_slider, |view, _, event, cx| {
            let SliderEvent::Change(value) = event;
            let Some(max) = view.vram_max_mb else {
                return;
            };
            if let Some(mb) = vram_slider_limit(value.start(), max) {
                view.set_vram_limit(mb, cx);
            }
        });
        let mut this = Self {
            game_id: game.id.clone(),
            game_name: Some(game.name.clone()),
            dlss_panel,
            loading: true,
            saving: false,
            optimizing: false,
            error: None,
            optimize_result: None,
            compat_notes: Vec::new(),
            compat_notes_for: None,
            toggles: GameConfigurationToggles::default(),
            custom_env_vars: Vec::new(),
            custom_wrappers: Vec::new(),
            custom_args: Vec::new(),
            vram_slider,
            vram_slider_width: px(0.),
            _vram_subscription: vram_subscription,
            vram_max_mb: None,
            system_info: SystemInfoStore::new().info,
            system_info_full: system::get_system_info(),
            pending_conflict: None,
            bottom: bottom_panels::BottomPanels::default(),
            _subscriptions: vec![dlss_subscription, dlss_observation, games_subscription],
        };
        this.start_load(game, cx);
        this
    }

    fn start_load(&mut self, game: Game, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let (result, vram_max_mb) = cx
                .background_executor()
                .spawn(async move { (load_game(game), system::vram::detect_max_mb()) })
                .await;
            this.update(cx, |view, cx| {
                view.loading = false;
                view.vram_max_mb = vram_max_mb;
                view.vram_slider.update(cx, |slider, cx| {
                    *slider = vram_slider_state(vram_max_mb.unwrap_or(0));
                    cx.notify();
                });
                match result {
                    Ok(LoadOutcome::Conflict {
                        game_name,
                        conflict,
                    }) => {
                        view.game_name = Some(game_name);
                        view.pending_conflict = Some(conflict);
                    }
                    Ok(LoadOutcome::Ready {
                        game_name,
                        config,
                        steam_options,
                    }) => {
                        view.game_name = Some(game_name);
                        match config {
                            Some(config) => view.apply_config(&config),
                            None => view.apply_parsed(&steam_options),
                        }
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_config(&mut self, config: &GameConfiguration) {
        self.toggles = config.toggles.clone();
        self.custom_env_vars = config.custom_env_vars.clone();
        self.custom_wrappers = config.custom_wrappers.clone();
        self.custom_args = config.custom_args.clone();
        self.retain_bottom_text(config.launch_options.clone());
        self.refresh_compat_notes();
    }

    fn apply_parsed(&mut self, options: &str) {
        // Map Steam's stable wrapper string to %command%, and strip any self-wrapper
        // tokens from the literal text before retain so command bytes and wrapper
        // rows stay aligned (no post-hoc filter that desyncs projection/reconcile).
        let options = protonbuddy_lib::launch_wrapper::strip_self_wrappers_from_recipe(options);
        // Hydrate toggles/overrides from that literal text; composed output is only
        // a projection until the user edits (see BottomPanels::retain / reconcile).
        self.retain_bottom_text(options);
        self.refresh_compat_notes();
    }

    fn composed_launch_options(&self) -> String {
        self.bottom.text(&compose_launch_options(
            &self.toggles,
            &self.custom_env_vars,
            &self.custom_wrappers,
            &self.custom_args,
        ))
    }

    fn build_configuration(&self, launch_options: String) -> GameConfiguration {
        GameConfiguration {
            game_id: self.game_id.clone(),
            toggles: self.toggles.clone(),
            custom_env_vars: self.custom_env_vars.clone(),
            custom_wrappers: self.custom_wrappers.clone(),
            custom_args: self.custom_args.clone(),
            launch_options,
            updated_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        }
    }

    fn set_toggle(&mut self, key: ToggleKey, value: bool, cx: &mut Context<Self>) {
        apply_toggle(&mut self.toggles, key, value);
        self.refresh_compat_notes();
        cx.notify();
    }

    fn set_vram_limit(&mut self, mb: u32, cx: &mut Context<Self>) {
        let mb = mb.min(self.vram_max_mb.unwrap_or(0));
        params::vram::set_reported_limit_mb(&mut self.custom_env_vars, (mb > 0).then_some(mb));
        self.refresh_compat_notes();
        cx.notify();
    }

    /// Match curated facts to local compositor/GPU/distro + current launch tokens.
    /// Display-only; never rewrites Steam launch strings. Not a modal — inline notes only.
    fn refresh_compat_notes(&mut self) {
        let composed = self.composed_launch_options();
        if self.compat_notes_for.as_deref() == Some(composed.as_str()) {
            return;
        }
        self.compat_notes =
            compat_facts::warnings_for(&self.system_info_full, &[composed.as_str()]);
        self.compat_notes_for = Some(composed);
    }

    fn render_compat_notes(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        if self.compat_notes.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let border = theme.border;
        let muted_fg = theme.muted_foreground;
        let warning = theme.warning;
        let mut section = v_flex()
            .gap_2()
            .p_4()
            .border_1()
            .border_color(border)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Local compatibility notes"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(muted_fg)
                    .child(
                        "Based on this machine’s compositor/hardware (local only — not shared). \
                         These notes never rewrite your Steam launch string.",
                    ),
            );
        for note in &self.compat_notes {
            let accent = match note.relation {
                Relation::Incompatible | Relation::Degraded => warning,
                Relation::Requires | Relation::Preferred => muted_fg,
            };
            let mut card = v_flex()
                .gap_1()
                .p_3()
                .border_1()
                .border_color(border)
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent)
                                .child(note.relation.as_str().to_ascii_uppercase()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(muted_fg)
                                .child(format!(
                                    "{} · {} {}",
                                    note.subject,
                                    note.context_kind.as_str(),
                                    note.context_id
                                )),
                        ),
                )
                .child(div().text_sm().child(note.summary.clone()));
            if let Some(url) = &note.evidence_url {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .font_family(theme.mono_font_family.clone())
                        .child(url.clone()),
                );
            }
            section = section.child(card);
        }
        Some(section.into_any_element())
    }

    /// Conflict resolution: overwrite Steam with the ProtonBuddy wrapper, then
    /// load the saved configuration (mirrors `useProtonBuddyConfig`).
    fn use_protonbuddy_config(&mut self, saved_options: String, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        cx.notify();
        let this = cx.weak_entity();
        let game_id = self.game_id.clone();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let outcome = publish_launch_options_to_steam(&game_id, &saved_options)?;
                    let config = PerformanceStore::load_config(&game_id).ok().flatten();
                    Ok::<_, String>((config, saved_options, outcome.warning))
                })
                .await;
            this.update(cx, |view, cx| {
                view.loading = false;
                match result {
                    Ok((Some(config), _, warning)) => {
                        view.apply_config(&config);
                        view.error = warning;
                    }
                    Ok((None, saved_options, warning)) => {
                        view.apply_parsed(&saved_options);
                        view.error = warning;
                    }
                    Err(e) => view.error = Some(format!("Failed to restore config: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Conflict resolution: parse the Steam options into the model and persist
    /// them to the database (mirrors `useSteamConfig`).
    fn use_steam_config(&mut self, steam_options: String, cx: &mut Context<Self>) {
        // The stable wrapper string is not a recipe — keep / reload the store.
        if protonbuddy_lib::is_wrapper_launch_options(&steam_options) {
            self.error = None;
            let game_id = self.game_id.clone();
            let this = cx.weak_entity();
            cx.spawn(async move |_, cx| {
                let config = cx
                    .background_executor()
                    .spawn(async move { PerformanceStore::load_config(&game_id).ok().flatten() })
                    .await;
                this.update(cx, |view, cx| {
                    if let Some(config) = config {
                        view.apply_config(&config);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return;
        }
        self.apply_parsed(&steam_options);
        self.error = None;
        cx.notify();
        // Persist the adopted Steam recipe locally (Steam will get the wrapper on save).
        let config = self.build_configuration(steam_options);
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { PerformanceStore::save_config(&config) })
                .await;
            this.update(cx, |view, cx| {
                if let Err(e) = result {
                    view.error = Some(format!("Failed to adopt Steam config: {e}"));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Save the structured recipe locally and publish `protonbuddy %command%` to Steam.
    fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving || self.dlss_panel.read(cx).is_busy() {
            return;
        }
        self.saving = true;
        self.error = None;
        params::vram::cap_reported_limit_mb(&mut self.custom_env_vars, self.vram_max_mb);
        cx.notify();
        let config = self.build_configuration(self.composed_launch_options());
        let dlss = self.dlss_panel.update(cx, |panel, cx| panel.begin_save(cx));
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some(dlss) = dlss {
                        dlss.apply()?;
                    }
                    PerformanceStore::save_config(&config)?;
                    let outcome =
                        publish_launch_options_to_steam(&config.game_id, &config.launch_options)?;
                    Ok::<_, String>(outcome.warning)
                })
                .await;
            this.update(cx, |view, cx| {
                view.saving = false;
                view.dlss_panel
                    .update(cx, |panel, cx| panel.finish_save(result.is_ok(), cx));
                match result {
                    Ok(None) => cx.emit(NavigateBack),
                    Ok(Some(warning)) => {
                        // Keep the editor open so the PATH / shim warning is visible.
                        view.error = Some(warning);
                    }
                    Err(e) => view.error = Some(format!("Failed to save: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Run the optimizer on the background executor and show its suggestions.
    /// When telemetry is enabled, community recommendations are fetched in the
    /// background and appended to the result text. They are display-only and
    /// never applied automatically.
    fn optimize(&mut self, cx: &mut Context<Self>) {
        if self.optimizing {
            return;
        }
        self.optimizing = true;
        self.error = None;
        cx.notify();
        let game_id = self.game_id.clone();
        let game_id2 = game_id.clone();
        let system_info = self.system_info_full.clone();
        let settings = protonbuddy_lib::settings::load();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let local_result = cx
                .background_executor()
                .spawn(async move { cli_optimize_game(&game_id) })
                .await;

            #[cfg(feature = "telemetry")]
            let community = if settings.telemetry_enabled() {
                let bucket = protonbuddy_lib::fingerprint::hardware_bucket(&system_info);
                cx.background_executor()
                    .spawn(async move {
                        let transport = telemetry::AttohttpcTransport;
                        telemetry::fetch_recommendations(&transport, &settings, &game_id2, &bucket)
                    })
                    .await
            } else {
                Vec::new()
            };
            #[cfg(not(feature = "telemetry"))]
            let community: Vec<telemetry::CommunityRecommendation> = Vec::new();

            this.update(cx, |view, cx| {
                view.optimizing = false;
                match local_result {
                    Ok(mut text) => {
                        // human_report already embeds Compat Notes; strip so we can
                        // rebuild a single merged section (local + community subjects).
                        if let Some(idx) = text.find("\n\n--- Compat Notes ---") {
                            text.truncate(idx);
                        }
                        let proposal_line = text.lines().next().unwrap_or("").to_owned();
                        #[cfg(feature = "telemetry")]
                        if !community.is_empty() {
                            text.push_str("\n\n--- Community Recommendations ---\n");
                            for rec in &community {
                                let fps_str = rec
                                    .fps_avg
                                    .map(|f| format!(", avg FPS {:.1}", f))
                                    .unwrap_or_default();
                                text.push_str(&format!(
                                    "({} submissions{})  {}\n",
                                    rec.submissions, fps_str, rec.launch_options
                                ));
                            }
                        }
                        let composed = view.composed_launch_options();
                        let mut fragments: Vec<&str> =
                            vec![composed.as_str(), proposal_line.as_str()];
                        #[cfg(feature = "telemetry")]
                        for rec in &community {
                            fragments.push(rec.launch_options.as_str());
                        }
                        let notes =
                            compat_facts::warnings_for(&view.system_info_full, &fragments);
                        text.push_str(&compat_facts::format_warnings_section(&notes));
                        view.optimize_result = Some(text);
                        view.refresh_compat_notes();
                    }
                    Err(e) => view.error = Some(format!("Failed to optimize: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_conflict_dialog(
        &mut self,
        conflict: LaunchOptionsConflict,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.weak_entity();
        let saved_options = conflict.saved_options.clone();
        let steam_options = conflict.steam_options.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_ok = view.clone();
            let saved = saved_options.clone();
            let view_cancel = view.clone();
            let steam = steam_options.clone();
            dialog
                .title("Launch Options Conflict Detected")
                .w(px(560.))
                .child(div().text_sm().child(
                    "The launch options in Steam have been modified outside of ProtonBuddy. \
                         Please choose which configuration to use:",
                ))
                .child(conflict_option_block(
                    "ProtonBuddy Configuration",
                    saved_options.clone(),
                    "Stores this recipe and sets Steam to protonbuddy %command%",
                    cx,
                ))
                .child(conflict_option_block(
                    "Steam Configuration",
                    steam_options.clone(),
                    "This will update ProtonBuddy with Steam's settings",
                    cx,
                ))
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Use ProtonBuddy Config")
                        .cancel_text("Use Steam Config"),
                )
                .confirm()
                .keyboard(false)
                .on_ok(move |_, _, cx| {
                    view_ok
                        .update(cx, |v, cx| v.use_protonbuddy_config(saved.clone(), cx))
                        .is_ok()
                })
                .on_cancel(move |_, _, cx| {
                    view_cancel
                        .update(cx, |v, cx| v.use_steam_config(steam.clone(), cx))
                        .is_ok()
                })
        });
    }

    fn render_toggle_card(&self, spec: &ToggleSpec, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let checked = toggle_value(&self.toggles, spec.key);
        let available = !spec.requires_gamemode || self.system_info.has_gamemode;
        let key = spec.key;

        v_flex()
            .flex_1()
            .min_w(px(240.))
            .min_h(px(160.))
            .p_4()
            .gap_2()
            .border_1()
            .border_color(theme.border)
            .bg(if checked {
                theme.primary.alpha(0.1)
            } else {
                theme.popover
            })
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_family(theme.mono_font_family.clone())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(spec.title),
                    )
                    .child(
                        Switch::new(("toggle", key as usize))
                            .checked(checked)
                            .disabled(!available)
                            .on_click(cx.listener(move |this, value, _, cx| {
                                this.set_toggle(key, *value, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(spec.description),
            )
            .child(
                div()
                    .text_xs()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.accent_foreground)
                    .child(spec.launch_option),
            )
            .when(!available, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(theme.warning)
                        .child("Not available on this system"),
                )
            })
    }

    fn render_toggle_section(
        &self,
        title: &'static str,
        specs: &[ToggleSpec],
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let cards = specs
            .iter()
            .map(|spec| self.render_toggle_card(spec, cx).into_any_element())
            .collect::<Vec<_>>();

        let theme = cx.theme();
        v_flex()
            .gap_3()
            .p_4()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_lg()
                    .font_family(theme.mono_font_family.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_ascii_uppercase()),
            )
            .child(h_flex().items_start().flex_wrap().gap_3().children(cards))
    }

    fn render_vram_limit(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let view = cx.entity();
        let mb = params::vram::reported_limit_mb(&self.custom_env_vars).unwrap_or(0);
        let max = self.vram_max_mb.unwrap_or(0);
        let step = u32::from(VRAM_STEP_MB);
        let lower = mb.min(max).saturating_sub(1) / step * step;
        let higher = ((mb.min(max) / step + 1) * step).min(max);
        let label = if mb == 0 {
            "Off (driver default)".to_string()
        } else {
            format!("{:.1} GiB", f64::from(mb) / 1024.)
        };

        v_flex()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_family(theme.mono_font_family.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("PERFORMANCE"),
            )
            .child(
                v_flex()
                    .p_4()
                    .gap_3()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Reported VRAM"),
                            )
                            .child(div().text_sm().child(label)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.foreground)
                            .child("Changes the VRAM reported to the game, not a hard allocation cap. Games may ignore it."),
                    )
                    .child(
                        div()
                            .child(Slider::new(&self.vram_slider).disabled(self.saving || max == 0))
                            .on_children_prepainted(move |bounds, window, cx| {
                                let Some(bounds) = bounds.first() else {
                                    return;
                                };
                                view.update(cx, |view, cx| {
                                    if view.vram_slider_width != bounds.size.width {
                                        view.vram_slider_width = bounds.size.width;
                                        // The slider records its track bounds during prepaint.
                                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                                    }
                                });
                            }),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .text_sm()
                            .text_color(theme.foreground)
                            .child("Off")
                            .child(match self.vram_max_mb {
                                Some(max) => format!("{:.1} GiB", f64::from(max) / 1024.),
                                None => "GPU VRAM unavailable".to_string(),
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("vram-decrease")
                                    .label("-0.5 GiB")
                                    .disabled(self.saving || mb == 0)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_vram_limit(lower, cx);
                                    })),
                            )
                            .child(
                                Button::new("vram-increase")
                                    .label("+0.5 GiB")
                                    .disabled(self.saving || mb >= max)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_vram_limit(higher, cx);
                                    })),
                            )
                            .child(
                                Button::new("vram-reset")
                                    .label("Use driver default")
                                    .disabled(self.saving || mb == 0)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_vram_limit(0, cx);
                                    })),
                            ),
                    ),
            )
    }
}

impl gpui::EventEmitter<NavigateBack> for GameEditView {}
impl gpui::EventEmitter<crate::ui::dlss_panel::DlssUpdated> for GameEditView {}

impl Render for GameEditView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        params::vram::cap_reported_limit_mb(&mut self.custom_env_vars, self.vram_max_mb);
        let projection = compose_launch_options(
            &self.toggles,
            &self.custom_env_vars,
            &self.custom_wrappers,
            &self.custom_args,
        );
        self.bottom.refresh(&projection);
        // Only recompute when the composed line changed — avoid mutating notes every
        // paint (keeps conflict/confirm dialog defer timing predictable).
        self.refresh_compat_notes();
        let mb = params::vram::reported_limit_mb(&self.custom_env_vars).unwrap_or(0);
        let value = vram_slider_value(mb, self.vram_max_mb.unwrap_or(0));
        if (self.vram_slider.read(cx).value().start() - value).abs() > f32::EPSILON {
            self.vram_slider
                .update(cx, |slider, cx| slider.set_value(value, window, cx));
        }

        // A pending conflict is surfaced via the root dialog layer; opening a
        // dialog mutates the Root entity, so defer it out of the render pass.
        if let Some(conflict) = self.pending_conflict.take() {
            cx.defer_in(window, move |this, window, cx| {
                this.show_conflict_dialog(conflict, window, cx);
            });
        }

        let theme = cx.theme();
        let border = theme.border;
        let muted_fg = theme.muted_foreground;
        let danger = theme.danger;
        let danger_fg = theme.danger_foreground;

        if self.loading {
            return v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_8()
                .child(div().text_color(muted_fg).child("Loading game..."))
                .into_any_element();
        }

        if self.game_name.is_none() {
            let error = self
                .error
                .clone()
                .unwrap_or_else(|| "Game not found".to_string());
            return v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_8()
                .gap_4()
                .child(div().text_color(danger).child(format!("Error: {error}")))
                .child(
                    Button::new("back-error")
                        .label("<- Back to Games")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigateBack))),
                )
                .into_any_element();
        }

        let game_name = self.game_name.clone().unwrap_or_default();
        let saving = self.saving;
        let dlss_busy = self.dlss_panel.read(cx).is_busy();
        let optimizing = self.optimizing;

        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .h(px(64.))
                    .px_4()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .bg(theme.sidebar)
                    .border_b_1()
                    .border_color(border)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .items_center()
                            .child(
                                Button::new("back")
                                    .label("<- Back")
                                    .with_variant(ButtonVariant::Secondary)
                                    .disabled(saving || dlss_busy)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigateBack))),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_lg()
                                    .font_family(theme.mono_font_family.clone())
                                    .font_weight(FontWeight::BOLD)
                                    .child(game_name),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new("optimize")
                                    .label(if optimizing {
                                        "Optimizing..."
                                    } else {
                                        "Optimize"
                                    })
                                    .loading(optimizing)
                                    .on_click(cx.listener(|this, _, _, cx| this.optimize(cx))),
                            )
                            .child(
                                Button::new("save")
                                    .label(if saving { "Saving..." } else { "Save" })
                                    .with_variant(ButtonVariant::Primary)
                                    .text_color(theme.primary_foreground)
                                    .loading(saving)
                                    .disabled(saving || dlss_busy)
                                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("game-edit-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .p_4()
                    .gap_4()
                    .child(
                        h_flex()
                            .gap_2()
                            .pb_2()
                            .border_b_1()
                            .border_color(border)
                            .child(
                                Button::new("tab-configuration")
                                    .label("Configuration")
                                    .with_variant(ButtonVariant::Primary),
                            )
                            .child(
                                Button::new("tab-performance")
                                    .label("Performance")
                                    .disabled(true),
                            ),
                    )
                    .when_some(self.error.clone(), |this, error| {
                        this.child(div().p_3().bg(danger).text_color(danger_fg).child(error))
                    })
                    .child(
                        self.render_toggle_section("Graphics", GRAPHICS_SPECS, cx)
                            .into_any_element(),
                    )
                    .child(
                        self.render_toggle_section("Boosters", BOOSTER_SPECS, cx)
                            .into_any_element(),
                    )
                    .when_some(self.render_compat_notes(cx), |this, notes| this.child(notes))
                    .child(self.dlss_panel.clone())
                    .child(self.render_vram_limit(cx).into_any_element())
                    .child(self.render_launch_options(cx).into_any_element())
                    .child(self.render_custom_options(cx).into_any_element())
                    .when_some(self.optimize_result.clone(), |this, text| {
                        this.child(
                            v_flex()
                                .gap_2()
                                .p_4()
                                .border_1()
                                .border_color(border)
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Optimization Suggestions"),
                                )
                                .child(div().text_sm().text_color(muted_fg).child(text)),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
