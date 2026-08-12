use crate::ui::state::{PerformanceStore, SystemInfoSnapshot, SystemInfoStore};
use gpui::{Context, Entity, FontWeight, Render, Subscription, Window, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputEvent, InputState},
    switch::Switch,
    tag::Tag,
    v_flex,
};
use protonbuddy_lib::commands::{
    check_launch_options_conflict, cli_optimize_game, save_launch_options_to_vdf,
};
use protonbuddy_lib::models::{
    EnvVarEntry, Game, GameConfiguration, GameConfigurationToggles, LaunchOptionsConflict,
    SystemInfo,
};
use protonbuddy_lib::{params, system};
#[cfg(feature = "telemetry")]
use protonbuddy_lib::telemetry;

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
    users: &'static str,
    similar_setup: &'static str,
    /// Requires the gamemode daemon to be available on this system.
    requires_gamemode: bool,
}

const BOOSTER_SPECS: &[ToggleSpec] = &[
    ToggleSpec {
        key: ToggleKey::GameMode,
        title: "GameMode",
        description: "Activates GameMode daemon for CPU/GPU optimization and reduced latency",
        launch_option: "gamemoderun %command%",
        users: "17,249",
        similar_setup: "300",
        requires_gamemode: true,
    },
    ToggleSpec {
        key: ToggleKey::AsyncCompute,
        title: "Async Compute",
        description: "Enables asynchronous shader compilation for improved performance",
        launch_option: "DXVK_ASYNC=1 %command%",
        users: "2,237",
        similar_setup: "23",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::DisableEsync,
        title: "Disable ESYNC",
        description: "Disables experimental synchronization for better compatibility",
        launch_option: "PROTON_NO_ESYNC=1 %command%",
        users: "1,310",
        similar_setup: "0",
        requires_gamemode: false,
    },
];

const GRAPHICS_SPECS: &[ToggleSpec] = &[
    ToggleSpec {
        key: ToggleKey::ForceVulkan,
        title: "Force Vulkan",
        description: "Forces the game to use Vulkan graphics API",
        launch_option: "PROTON_USE_WINED3D=0 %command%",
        users: "17,249",
        similar_setup: "300",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::ForceOpengl,
        title: "Force OpenGL",
        description: "Forces Proton to use OpenGL instead of Vulkan for compatibility",
        launch_option: "PROTON_USE_WINED3D=1 %command%",
        users: "2,237",
        similar_setup: "23",
        requires_gamemode: false,
    },
    ToggleSpec {
        key: ToggleKey::NvidiaApi,
        title: "NVIDIA API Support",
        description: "Enables NVIDIA-specific features like DLSS and RTX",
        launch_option: "PROTON_ENABLE_NVAPI=1 %command%",
        users: "1,310",
        similar_setup: "0",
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
    for part in before_command.split_whitespace() {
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
        args.extend(after_command.split_whitespace().map(|s| s.to_string()));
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
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(
            div()
                .p_2()
                .rounded_md()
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

/// The single-input custom option lists (wrappers and application args).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomListKind {
    Wrappers,
    Args,
}

impl CustomListKind {
    fn items(self, view: &GameEditView) -> &[String] {
        match self {
            Self::Wrappers => &view.custom_wrappers,
            Self::Args => &view.custom_args,
        }
    }

    fn remove(self, view: &mut GameEditView, index: usize) {
        match self {
            Self::Wrappers => {
                view.custom_wrappers.remove(index);
            }
            Self::Args => {
                view.custom_args.remove(index);
            }
        }
    }

    fn input(self, view: &GameEditView) -> &Entity<InputState> {
        match self {
            Self::Wrappers => view.wrapper_input.as_ref().expect("inputs initialized"),
            Self::Args => view.arg_input.as_ref().expect("inputs initialized"),
        }
    }

    fn add(self, view: &mut GameEditView, window: &mut Window, cx: &mut Context<GameEditView>) {
        match self {
            Self::Wrappers => view.add_wrapper(window, cx),
            Self::Args => view.add_arg(window, cx),
        }
    }

    fn remove_id_prefix(self) -> &'static str {
        match self {
            Self::Wrappers => "remove-wrapper",
            Self::Args => "remove-arg",
        }
    }

    fn add_id(self) -> &'static str {
        match self {
            Self::Wrappers => "add-wrapper",
            Self::Args => "add-arg",
        }
    }
}

pub struct GameEditView {
    pub game_id: String,
    game_name: Option<String>,
    loading: bool,
    saving: bool,
    optimizing: bool,
    error: Option<String>,
    optimize_result: Option<String>,
    toggles: GameConfigurationToggles,
    custom_env_vars: Vec<EnvVarEntry>,
    custom_wrappers: Vec<String>,
    custom_args: Vec<String>,
    system_info: SystemInfoSnapshot,
    system_info_full: SystemInfo,
    pending_conflict: Option<LaunchOptionsConflict>,
    env_key_input: Option<Entity<InputState>>,
    env_value_input: Option<Entity<InputState>>,
    wrapper_input: Option<Entity<InputState>>,
    arg_input: Option<Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
}

impl GameEditView {
    pub fn new(game: Game, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            game_id: game.id.clone(),
            game_name: Some(game.name.clone()),
            loading: true,
            saving: false,
            optimizing: false,
            error: None,
            optimize_result: None,
            toggles: GameConfigurationToggles::default(),
            custom_env_vars: Vec::new(),
            custom_wrappers: Vec::new(),
            custom_args: Vec::new(),
            system_info: SystemInfoStore::new().info,
            system_info_full: system::get_system_info(),
            pending_conflict: None,
            env_key_input: None,
            env_value_input: None,
            wrapper_input: None,
            arg_input: None,
            _subscriptions: Vec::new(),
        };
        this.start_load(game, cx);
        this
    }

    fn start_load(&mut self, game: Game, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_game(game) })
                .await;
            this.update(cx, |view, cx| {
                view.loading = false;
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
    }

    fn apply_parsed(&mut self, options: &str) {
        let (toggles, env_vars, wrappers, args) = parse_launch_options(options);
        self.toggles = toggles;
        self.custom_env_vars = env_vars;
        self.custom_wrappers = wrappers;
        self.custom_args = args;
    }

    fn composed_launch_options(&self) -> String {
        compose_launch_options(
            &self.toggles,
            &self.custom_env_vars,
            &self.custom_wrappers,
            &self.custom_args,
        )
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
        cx.notify();
    }

    /// Conflict resolution: overwrite Steam with the ProtonBuddy config, then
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
                    save_launch_options_to_vdf(&game_id, &saved_options)?;
                    let config = PerformanceStore::load_config(&game_id).ok().flatten();
                    Ok::<_, String>((config, saved_options))
                })
                .await;
            this.update(cx, |view, cx| {
                view.loading = false;
                match result {
                    Ok((Some(config), _)) => view.apply_config(&config),
                    Ok((None, saved_options)) => view.apply_parsed(&saved_options),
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
        self.apply_parsed(&steam_options);
        self.error = None;
        cx.notify();
        // Persist the adopted Steam options exactly as Steam has them.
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

    /// Save the structured configuration to the database and the composed
    /// launch options to Steam (mirrors `handleSave`).
    fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        cx.notify();
        let config = self.build_configuration(self.composed_launch_options());
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    PerformanceStore::save_config(&config)?;
                    save_launch_options_to_vdf(&config.game_id, &config.launch_options)?;
                    Ok::<_, String>(())
                })
                .await;
            this.update(cx, |view, cx| {
                view.saving = false;
                match result {
                    Ok(()) => cx.emit(NavigateBack),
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
                        view.optimize_result = Some(text);
                    }
                    Err(e) => view.error = Some(format!("Failed to optimize: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn add_env_var(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(key_input), Some(value_input)) =
            (self.env_key_input.clone(), self.env_value_input.clone())
        else {
            return;
        };
        let key = key_input.read(cx).value().trim().to_string();
        let value = value_input.read(cx).value().trim().to_string();
        if key.is_empty() || value.is_empty() {
            return;
        }
        self.custom_env_vars.push(EnvVarEntry { key, value });
        key_input.update(cx, |state, cx| state.set_value("", window, cx));
        value_input.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    fn add_wrapper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.wrapper_input.clone() else {
            return;
        };
        let wrapper = input.read(cx).value().trim().to_string();
        if wrapper.is_empty() {
            return;
        }
        self.custom_wrappers.push(wrapper);
        input.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    fn add_arg(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.arg_input.clone() else {
            return;
        };
        let arg = input.read(cx).value().trim().to_string();
        if arg.is_empty() {
            return;
        }
        self.custom_args.push(arg);
        input.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    /// Classify a single launch-option token against the whitelist. Returns
    /// `true` when the token matches a known, applicable parameter.
    fn is_option_recognized(&self, token: &str) -> bool {
        let game_id = self.game_id.parse::<u32>().unwrap_or(0);
        let breakdown = params::breakdown_launch_options(
            token,
            &self.system_info_full,
            &self.system_info_full.distro,
            game_id,
        );
        breakdown
            .iter()
            .any(|param| param.description != "Custom parameter")
    }

    /// Input entities need a Window to be created, which the constructor does
    /// not have, so they are created lazily on first render.
    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.env_key_input.is_some() {
            return;
        }

        let env_key = cx.new(|cx| InputState::new(window, cx).placeholder("KEY"));
        let env_value = cx.new(|cx| InputState::new(window, cx).placeholder("value"));
        let wrapper =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g., mangohud, obs-gamecapture"));
        let arg = cx.new(|cx| InputState::new(window, cx).placeholder("e.g., --fullscreen, -novid"));

        self._subscriptions = vec![
            cx.subscribe_in(&env_key, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.add_env_var(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&env_value, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.add_env_var(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&wrapper, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.add_wrapper(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&arg, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.add_arg(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
        ];

        self.env_key_input = Some(env_key);
        self.env_value_input = Some(env_value);
        self.wrapper_input = Some(wrapper);
        self.arg_input = Some(arg);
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
                .child(
                    div().text_sm().child(
                        "The launch options in Steam have been modified outside of ProtonBuddy. \
                         Please choose which configuration to use:",
                    ),
                )
                .child(conflict_option_block(
                    "ProtonBuddy Configuration",
                    saved_options.clone(),
                    "This will overwrite the Steam launch options",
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
            .w(px(340.))
            .p_4()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(if checked { theme.primary } else { theme.border })
            .bg(if checked {
                theme.primary.alpha(0.12)
            } else {
                theme.muted.alpha(0.3)
            })
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(spec.title))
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
                    .text_color(theme.muted_foreground)
                    .child(spec.launch_option),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "Used by {} players and {} with a setup similar to yours",
                        spec.users, spec.similar_setup
                    )),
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

        v_flex()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(h_flex().flex_wrap().gap_3().children(cards))
    }

    fn render_launch_options(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let launch_options = self.composed_launch_options();

        v_flex()
            .gap_2()
            .p_4()
            .rounded_md()
            .border_1()
            .border_color(theme.primary)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Launch Options"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child("ENV_VARS -> WRAPPERS -> %command% -> ARGS"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("GENERATED LAUNCH COMMAND"),
            )
            .child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(theme.muted)
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .child(launch_options),
            )
    }

    fn render_env_vars_column(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let key_input = self.env_key_input.clone().expect("inputs initialized");
        let value_input = self.env_value_input.clone().expect("inputs initialized");
        let can_add = !key_input.read(cx).value().trim().is_empty()
            && !value_input.read(cx).value().trim().is_empty();

        let entries = self
            .custom_env_vars
            .iter()
            .enumerate()
            .map(|(ix, env)| {
                let token = format!("{}={}", env.key, env.value);
                let recognized = self.is_option_recognized(&token);
                h_flex()
                    .justify_between()
                    .items_center()
                    .p_1()
                    .rounded_md()
                    .bg(theme.muted.alpha(0.3))
                    .child(
                        div()
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .child(token),
                    )
                    .when(!recognized, |this| {
                        this.child(
                            Tag::warning()
                                .small()
                                .child("unverified"),
                        )
                    })
                    .child(
                        Button::new(("remove-env", ix))
                            .label("x")
                            .with_variant(ButtonVariant::Ghost)
                            .xsmall()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.custom_env_vars.remove(ix);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        v_flex()
            .w(px(320.))
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Environment Variables"),
            )
            .child(
                v_flex()
                    .gap_1()
                    .p_2()
                    .min_h(px(80.))
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .children(entries),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&key_input)))
                    .child(div().text_color(theme.muted_foreground).child("="))
                    .child(div().flex_1().child(Input::new(&value_input)))
                    .child(
                        Button::new("add-env")
                            .label("+")
                            .with_variant(ButtonVariant::Primary)
                            .small()
                            .disabled(!can_add)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_env_var(window, cx)),
                            ),
                    ),
            )
    }

    fn render_list_column(
        &self,
        kind: CustomListKind,
        title: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let input = kind.input(self).clone();
        let can_add = !input.read(cx).value().trim().is_empty();

        let entries = kind
            .items(self)
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let recognized = self.is_option_recognized(item);
                h_flex()
                    .justify_between()
                    .items_center()
                    .p_1()
                    .rounded_md()
                    .bg(theme.muted.alpha(0.3))
                    .child(
                        div()
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .child(item.clone()),
                    )
                    .when(!recognized, |this| {
                        this.child(
                            Tag::warning()
                                .small()
                                .child("unverified"),
                        )
                    })
                    .child(
                        Button::new((kind.remove_id_prefix(), ix))
                            .label("x")
                            .with_variant(ButtonVariant::Ghost)
                            .xsmall()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                kind.remove(this, ix);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        v_flex()
            .w(px(320.))
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                v_flex()
                    .gap_1()
                    .p_2()
                    .min_h(px(80.))
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .children(entries),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&input)))
                    .child(
                        Button::new(kind.add_id())
                            .label("+")
                            .with_variant(ButtonVariant::Primary)
                            .small()
                            .disabled(!can_add)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                kind.add(this, window, cx);
                            })),
                    ),
            )
    }

    fn render_custom_options(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        v_flex()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Custom Options"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Add your own environment variables, wrappers, and application arguments."),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .child(self.render_env_vars_column(cx).into_any_element())
                    .child(
                        self.render_list_column(CustomListKind::Wrappers, "Wrappers", cx)
                            .into_any_element(),
                    )
                    .child(
                        self.render_list_column(
                            CustomListKind::Args,
                            "Application Arguments",
                            cx,
                        )
                        .into_any_element(),
                    ),
            )
    }
}

impl gpui::EventEmitter<NavigateBack> for GameEditView {}

impl Render for GameEditView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);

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
                .size_full()
                .p_8()
                .child(div().text_color(muted_fg).child("Loading game..."))
                .into_any_element();
        }

        if self.game_name.is_none() {
            let error = self.error.clone().unwrap_or_else(|| "Game not found".to_string());
            return v_flex()
                .size_full()
                .p_8()
                .gap_4()
                .child(
                    div()
                        .text_color(danger)
                        .child(format!("Error: {error}")),
                )
                .child(
                    Button::new("back-error")
                        .label("<- Back to Games")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigateBack))),
                )
                .into_any_element();
        }

        let game_name = self.game_name.clone().unwrap_or_default();
        let saving = self.saving;
        let optimizing = self.optimizing;

        v_flex()
            .id("game-edit-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_8()
            .gap_6()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap_3()
                            .items_center()
                            .child(
                                Button::new("back")
                                    .label("<- Back")
                                    .with_variant(ButtonVariant::Secondary)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigateBack))),
                            )
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .child(game_name),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("optimize")
                                    .label(if optimizing { "Optimizing..." } else { "Optimize" })
                                    .loading(optimizing)
                                    .on_click(cx.listener(|this, _, _, cx| this.optimize(cx))),
                            )
                            .child(
                                Button::new("save")
                                    .label(if saving { "Saving..." } else { "Save" })
                                    .with_variant(ButtonVariant::Primary)
                                    .loading(saving)
                                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                            ),
                    ),
            )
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
                this.child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(danger)
                        .text_color(danger_fg)
                        .child(error),
                )
            })
            .child(
                self.render_toggle_section("Boosters", BOOSTER_SPECS, cx)
                    .into_any_element(),
            )
            .child(
                self.render_toggle_section("Graphics", GRAPHICS_SPECS, cx)
                    .into_any_element(),
            )
            .child(self.render_launch_options(cx).into_any_element())
            .child(self.render_custom_options(cx).into_any_element())
            .when_some(self.optimize_result.clone(), |this, text| {
                this.child(
                    v_flex()
                        .gap_2()
                        .p_4()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Optimization Suggestions"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted_fg)
                                .child(text),
                        ),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toggles(
        game_mode: bool,
        async_compute: bool,
        disable_esync: bool,
        force_vulkan: bool,
        force_opengl: bool,
        nvidia_api: bool,
    ) -> GameConfigurationToggles {
        GameConfigurationToggles {
            game_mode,
            async_compute,
            disable_esync,
            force_vulkan,
            force_opengl,
            nvidia_api,
        }
    }

    fn env(key: &str, value: &str) -> EnvVarEntry {
        EnvVarEntry {
            key: key.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn compose_launch_options_gamemode_and_async() {
        let t = toggles(true, true, false, false, false, false);
        assert_eq!(
            compose_launch_options(&t, &[], &[], &[]),
            "DXVK_ASYNC=1 gamemoderun %command%"
        );
    }

    #[test]
    fn compose_launch_options_full_ordering() {
        // ENV_VARS (toggles, then custom) -> WRAPPERS -> %command% -> ARGS
        let t = toggles(true, true, true, false, true, true);
        let env_vars = vec![env("MANGOHUD", "1")];
        let wrappers = vec!["obs-gamecapture".to_string()];
        let args = vec!["--fullscreen".to_string(), "-novid".to_string()];
        assert_eq!(
            compose_launch_options(&t, &env_vars, &wrappers, &args),
            "DXVK_ASYNC=1 PROTON_NO_ESYNC=1 PROTON_USE_WINED3D=1 PROTON_ENABLE_NVAPI=1 \
             MANGOHUD=1 gamemoderun obs-gamecapture %command% --fullscreen -novid"
        );
    }

    #[test]
    fn compose_launch_options_empty_is_command_only() {
        let t = GameConfigurationToggles::default();
        assert_eq!(compose_launch_options(&t, &[], &[], &[]), "%command%");
    }

    #[test]
    fn parse_launch_options_recovers_env_var_gamemode_and_arg() {
        let (t, env_vars, wrappers, args) =
            parse_launch_options("MANGOHUD=1 gamemoderun %command% --fullscreen");
        assert!(t.game_mode);
        assert!(!t.async_compute);
        assert!(!t.disable_esync);
        assert!(!t.force_vulkan);
        assert!(!t.force_opengl);
        assert!(!t.nvidia_api);
        assert_eq!(env_vars.len(), 1);
        assert_eq!(env_vars[0].key, "MANGOHUD");
        assert_eq!(env_vars[0].value, "1");
        assert!(wrappers.is_empty());
        assert_eq!(args, vec!["--fullscreen".to_string()]);
    }

    #[test]
    fn parse_launch_options_skips_presets_keeps_custom() {
        let (t, env_vars, wrappers, args) = parse_launch_options(
            "DXVK_ASYNC=1 PROTON_USE_WINED3D=0 FOO=bar=baz mangohud gamemoderun %command% -novid",
        );
        assert!(t.async_compute);
        assert!(t.force_vulkan);
        assert!(!t.force_opengl);
        assert!(t.game_mode);
        assert_eq!(env_vars.len(), 1);
        assert_eq!(env_vars[0].key, "FOO");
        assert_eq!(env_vars[0].value, "bar=baz");
        assert_eq!(wrappers, vec!["mangohud".to_string()]);
        assert_eq!(args, vec!["-novid".to_string()]);
    }

    #[test]
    fn parse_launch_options_without_command_placeholder() {
        // Mirrors the Vue early return: only toggles are recovered.
        let (t, env_vars, wrappers, args) = parse_launch_options("PROTON_NO_ESYNC=1");
        assert!(t.disable_esync);
        assert!(env_vars.is_empty());
        assert!(wrappers.is_empty());
        assert!(args.is_empty());
    }

    #[test]
    fn parse_launch_options_roundtrips_through_compose() {
        let t = toggles(true, false, true, true, false, true);
        let env_vars = vec![env("MANGOHUD", "1")];
        let wrappers = vec!["mangohud".to_string()];
        let args = vec!["--fullscreen".to_string()];
        let composed = compose_launch_options(&t, &env_vars, &wrappers, &args);
        let (pt, penv, pwrappers, pargs) = parse_launch_options(&composed);
        assert_eq!(
            composed,
            compose_launch_options(&pt, &penv, &pwrappers, &pargs)
        );
    }

    #[test]
    fn apply_toggle_enforces_vulkan_opengl_exclusivity() {
        let mut t = GameConfigurationToggles::default();
        apply_toggle(&mut t, ToggleKey::ForceVulkan, true);
        assert!(t.force_vulkan);
        assert!(!t.force_opengl);

        apply_toggle(&mut t, ToggleKey::ForceOpengl, true);
        assert!(!t.force_vulkan);
        assert!(t.force_opengl);

        // Turning a toggle off never clears the other one.
        apply_toggle(&mut t, ToggleKey::ForceVulkan, true);
        apply_toggle(&mut t, ToggleKey::ForceOpengl, false);
        assert!(t.force_vulkan);
        assert!(!t.force_opengl);
    }
}
