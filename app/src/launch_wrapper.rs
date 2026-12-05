//! Steam launch wrapper: Steam holds `protonbuddy %command%`; ProtonBuddy expands
//! the stored per-game recipe at process start (env, wrappers, args).

use crate::params::launch_options::{LaunchError, LaunchText, TokenKind};
use crate::performance;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Stable Steam LaunchOptions string. Recipes live in ProtonBuddy's store.
pub const STEAM_WRAPPER_LAUNCH_OPTIONS: &str = "protonbuddy %command%";

/// True when Steam already points at the ProtonBuddy wrapper prefix.
pub fn is_wrapper_launch_options(options: &str) -> bool {
    let trimmed = options.trim();
    if trimmed == STEAM_WRAPPER_LAUNCH_OPTIONS {
        return true;
    }
    // Allow incidental whitespace around the two tokens.
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    tokens.len() == 2 && tokens[0] == "protonbuddy" && tokens[1] == "%command%"
}

/// Recipe text to load into the editor when Steam only has the wrapper string.
pub fn editor_recipe_from_steam_options(steam_options: &str) -> &str {
    if is_wrapper_launch_options(steam_options) {
        "%command%"
    } else {
        steam_options
    }
}

/// Drop `protonbuddy` / `protonbuddy-cli` wrapper tokens from literal launch text.
///
/// Other tokens keep their original spelling and relative spacing. Used so the
/// editor's retained command stays in sync with wrapper rows after load.
pub fn strip_self_wrappers_from_recipe(recipe: &str) -> String {
    let recipe = editor_recipe_from_steam_options(recipe);
    let parsed = LaunchText::parse(recipe);
    if !parsed.issues().is_empty() {
        return recipe.to_string();
    }

    let mut spans: Vec<_> = parsed
        .tokens()
        .iter()
        .filter_map(|token| match &token.kind {
            TokenKind::Wrapper(name) if is_self_wrapper_name(OsStr::new(name)) => {
                Some(token.span.clone())
            }
            _ => None,
        })
        .collect();
    if spans.is_empty() {
        return recipe.to_string();
    }

    spans.sort_by_key(|span| span.start);
    let mut out = recipe.to_string();
    for span in spans.into_iter().rev() {
        let mut start = span.start;
        let mut end = span.end;
        let bytes = out.as_bytes();
        if end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
            end += 1;
        } else if start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
            start -= 1;
        }
        out.replace_range(start..end, "");
    }

    let trimmed = out.trim();
    if trimmed.is_empty() {
        "%command%".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Whether this process invocation should expand a stored recipe and exec.
///
/// Steam sets `SteamAppId` / `SteamGameId` when launching a title. Known CLI
/// verbs stay on the CLI path even if those variables are inherited.
pub fn should_act_as_steam_wrapper(args: &[OsString]) -> bool {
    if args.len() <= 1 {
        return false;
    }
    let steam_launch =
        std::env::var_os("SteamAppId").is_some() || std::env::var_os("SteamGameId").is_some();
    if !steam_launch {
        return false;
    }
    let first = args.get(1).and_then(|s| s.to_str()).unwrap_or_default();
    !is_cli_verb(first)
}

fn is_cli_verb(first: &str) -> bool {
    matches!(
        first,
        "scan"
            | "parse-vdf"
            | "write-vdf"
            | "optimize"
            | "launch"
            | "list-launch-options"
            | "log-test"
            | "install-wrapper"
            | "wrap"
            | "help"
            | "-h"
            | "--help"
            | "-V"
            | "--version"
    )
}

/// Resolved argv + env overlays ready for `exec` (no shell).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedLaunch {
    pub env: Vec<(String, String)>,
    pub program: OsString,
    pub args: Vec<OsString>,
}

fn is_self_wrapper_name(name: &OsStr) -> bool {
    let raw = name.to_string_lossy();
    let base = Path::new(raw.as_ref())
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(raw.as_ref());
    matches!(base, "protonbuddy" | "protonbuddy-cli")
}

/// Collapse the stable Steam wrapper string (or empty) to a passthrough recipe.
pub fn normalize_recipe_for_expansion(recipe: &str) -> &str {
    let recipe = recipe.trim();
    if recipe.is_empty() || is_wrapper_launch_options(recipe) {
        "%command%"
    } else {
        recipe
    }
}

/// Expand a stored launch recipe around Steam's already-substituted command argv.
///
/// `steam_command` is everything Steam placed after `protonbuddy` once `%command%`
/// was replaced (Proton, game exe, Steam's own args). Leading `protonbuddy`
/// wrappers are dropped so expansion never re-execs this process.
pub fn expand_recipe(
    recipe: &str,
    steam_command: &[impl AsRef<OsStr>],
) -> Result<ExpandedLaunch, LaunchError> {
    let recipe = normalize_recipe_for_expansion(recipe);

    let parsed = LaunchText::parse(recipe);
    if let Some(issue) = parsed.issues().first() {
        return Err(*issue);
    }

    let mut env = Vec::new();
    let mut wrappers = Vec::new();
    let mut trailing = Vec::new();
    for token in parsed.tokens() {
        match &token.kind {
            TokenKind::Assignment { key, value } => env.push((key.clone(), value.clone())),
            TokenKind::Wrapper(name) => {
                if !is_self_wrapper_name(OsStr::new(name)) {
                    wrappers.push(OsString::from(name));
                }
            }
            TokenKind::Command => {}
            TokenKind::Argument(arg) => trailing.push(OsString::from(arg)),
        }
    }

    let mut argv: Vec<OsString> =
        Vec::with_capacity(wrappers.len() + steam_command.len() + trailing.len());
    argv.extend(wrappers);
    argv.extend(steam_command.iter().map(|s| s.as_ref().to_os_string()));
    argv.extend(trailing);

    if argv.is_empty() {
        return Err(LaunchError::Placeholder);
    }

    // Defensive: never exec ourselves even if a path slipped through.
    while argv
        .first()
        .is_some_and(|program| is_self_wrapper_name(program))
    {
        argv.remove(0);
    }
    if argv.is_empty() {
        return Err(LaunchError::Placeholder);
    }

    let program = argv.remove(0);
    Ok(ExpandedLaunch {
        env,
        program,
        args: argv,
    })
}

/// Load the stored recipe for a Steam app, if any.
pub fn load_stored_recipe(game_id: &str) -> Result<Option<String>, String> {
    let conn = performance::init_db()?;
    Ok(performance::load_game_configuration(&conn, game_id)?.map(|config| config.launch_options))
}

fn steam_app_id() -> Option<String> {
    std::env::var("SteamAppId")
        .ok()
        .filter(|id| !id.is_empty() && id != "0")
        .or_else(|| {
            std::env::var("SteamGameId")
                .ok()
                .filter(|id| !id.is_empty() && id != "0")
        })
}

/// Expand the stored recipe (or passthrough) and replace this process.
///
/// Never returns on success. On failure returns an error string for the caller
/// to print before exiting.
pub fn run_as_wrapper(steam_command: &[OsString]) -> Result<(), String> {
    if steam_command.is_empty() {
        return Err("Steam launch wrapper received an empty command".to_string());
    }

    let recipe = match steam_app_id() {
        Some(app_id) => match load_stored_recipe(&app_id) {
            Ok(recipe) => recipe.filter(|r| !r.trim().is_empty()),
            Err(err) => {
                tracing::warn!(
                    "failed to load stored launch recipe for {app_id}: {err}; passing Steam command through"
                );
                None
            }
        },
        None => None,
    };

    let expanded = match recipe.as_deref() {
        Some(recipe) => expand_recipe(recipe, steam_command).unwrap_or_else(|err| {
            tracing::warn!(
                "stored launch recipe could not be expanded ({err}); passing Steam command through"
            );
            passthrough(steam_command)
        }),
        None => passthrough(steam_command),
    };

    let mut command = Command::new(&expanded.program);
    command.args(&expanded.args);
    for (key, value) in &expanded.env {
        command.env(key, value);
    }
    let err = command.exec();
    Err(format!(
        "failed to exec {}: {err}",
        Path::new(&expanded.program).display()
    ))
}

fn passthrough(steam_command: &[OsString]) -> ExpandedLaunch {
    let mut argv: Vec<OsString> = steam_command.to_vec();
    let program = argv.remove(0);
    ExpandedLaunch {
        env: Vec::new(),
        program,
        args: argv,
    }
}

/// Target binary the shim should exec (AppImage path when nested, else this exe).
pub fn wrapper_target_exe() -> Result<PathBuf, String> {
    if let Ok(appimage) = std::env::var("APPIMAGE") {
        let path = PathBuf::from(appimage);
        if path.is_file() {
            return Ok(path);
        }
    }
    std::env::current_exe().map_err(|e| format!("failed to resolve current executable: {e}"))
}

/// `~/.local/bin/protonbuddy` shim path.
pub fn user_shim_path() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or_else(|| "home directory unavailable".to_string())?;
    Ok(home.join(".local/bin/protonbuddy"))
}

fn shell_single_quote(path: &Path) -> String {
    let raw = path.to_string_lossy();
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn paths_refer_to_same_location(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Install or refresh a shim at `shim` that execs `target`.
///
/// Refuses to truncate `target` itself (e.g. AppImage already named
/// `~/.local/bin/protonbuddy`).
pub fn install_user_shim_at(shim: &Path, target: &Path) -> Result<PathBuf, String> {
    if paths_refer_to_same_location(shim, target) {
        return Ok(shim.to_path_buf());
    }

    let bin_dir = shim
        .parent()
        .ok_or_else(|| "shim path has no parent".to_string())?;
    fs::create_dir_all(bin_dir)
        .map_err(|e| format!("failed to create {}: {e}", bin_dir.display()))?;

    let script = format!(
        "#!/bin/sh\n# ProtonBuddy Steam launch wrapper shim.\nexec {target} \"$@\"\n",
        target = shell_single_quote(target)
    );

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true).mode(0o755);
    let mut file = opts
        .open(shim)
        .map_err(|e| format!("failed to write {}: {e}", shim.display()))?;
    file.write_all(script.as_bytes())
        .map_err(|e| format!("failed to write {}: {e}", shim.display()))?;
    file.sync_all()
        .map_err(|e| format!("failed to sync {}: {e}", shim.display()))?;
    Ok(shim.to_path_buf())
}

/// Install or refresh `~/.local/bin/protonbuddy` so Steam can resolve the wrapper.
pub fn install_user_shim() -> Result<PathBuf, String> {
    install_user_shim_at(&user_shim_path()?, &wrapper_target_exe()?)
}

/// Whether `protonbuddy` resolves on PATH (Steam needs this for the stable string).
pub fn protonbuddy_resolvable_on_path() -> bool {
    which_protonbuddy().is_some()
}

fn which_protonbuddy() -> Option<PathBuf> {
    which_protonbuddy_in(std::env::var_os("PATH")?)
}

fn which_protonbuddy_in(path_value: impl AsRef<OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path_value.as_ref()).find_map(|dir| {
        let candidate = dir.join("protonbuddy");
        is_executable_file(&candidate).then_some(candidate)
    })
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

/// Result of publishing a recipe: Steam string written + whether wrapper mode is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    pub steam_launch_options: String,
    pub wrapper_active: bool,
    pub shim_path: Option<PathBuf>,
    pub warning: Option<String>,
}

/// Decide Steam LaunchOptions for a stored recipe given wrapper availability.
pub fn steam_options_for_recipe(recipe: &str, wrapper_resolvable: bool) -> (String, bool) {
    if wrapper_resolvable {
        (STEAM_WRAPPER_LAUNCH_OPTIONS.to_string(), true)
    } else {
        let steam = if recipe.trim().is_empty() || is_wrapper_launch_options(recipe) {
            "%command%".to_string()
        } else {
            recipe.to_string()
        };
        (steam, false)
    }
}

fn publish_outcome(
    recipe: &str,
    wrapper_resolvable: bool,
    shim_result: Result<PathBuf, String>,
) -> PublishOutcome {
    let shim_path = shim_result.as_ref().ok().cloned();
    let shim_error = shim_result.err();
    let (steam_launch_options, wrapper_active) =
        steam_options_for_recipe(recipe, wrapper_resolvable);

    if wrapper_active {
        PublishOutcome {
            steam_launch_options,
            wrapper_active,
            shim_path,
            warning: shim_error.map(|e| {
                format!("wrapper is on PATH but refreshing ~/.local/bin shim failed: {e}")
            }),
        }
    } else {
        let mut warning = String::from(
            "protonbuddy is not on PATH; wrote the full launch recipe to Steam so the game still starts. \
             Install the wrapper (`protonbuddy-cli install-wrapper`) and ensure ~/.local/bin is on PATH, then save again.",
        );
        if let Some(err) = shim_error {
            warning.push_str(&format!(" Shim install error: {err}"));
        } else if let Some(path) = &shim_path {
            warning.push_str(&format!(
                " Shim written to {} — add its directory to PATH for Steam.",
                path.display()
            ));
        }
        PublishOutcome {
            steam_launch_options,
            wrapper_active,
            shim_path,
            warning: Some(warning),
        }
    }
}

/// Persist the recipe locally (caller) then write Steam's LaunchOptions.
///
/// Prefers the stable wrapper string when `protonbuddy` is resolvable; otherwise
/// falls back to writing the full recipe so launches are not bricked.
pub fn choose_steam_launch_options(recipe: &str) -> PublishOutcome {
    let shim_result = install_user_shim();
    publish_outcome(recipe, protonbuddy_resolvable_on_path(), shim_result)
}

/// Compare Steam's LaunchOptions against the stored recipe under the wrapper model.
pub fn launch_options_conflict(saved_recipe: &str, steam_options: &str) -> bool {
    if is_wrapper_launch_options(steam_options) {
        // Steam delegates to ProtonBuddy; the store is authoritative.
        return false;
    }
    if is_wrapper_launch_options(saved_recipe) {
        // Store should hold the full recipe, not the wrapper string.
        return steam_options.trim() != STEAM_WRAPPER_LAUNCH_OPTIONS
            && steam_options.trim() != saved_recipe.trim();
    }
    saved_recipe.trim() != steam_options.trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn detects_stable_wrapper_string() {
        assert!(is_wrapper_launch_options("protonbuddy %command%"));
        assert!(is_wrapper_launch_options("  protonbuddy   %command%  "));
        assert!(!is_wrapper_launch_options("gamemoderun %command%"));
        assert!(!is_wrapper_launch_options(
            "protonbuddy gamemoderun %command%"
        ));
        assert!(!is_wrapper_launch_options("%command%"));
    }

    #[test]
    fn editor_recipe_avoids_persisting_wrapper_prefix() {
        assert_eq!(
            editor_recipe_from_steam_options("protonbuddy %command%"),
            "%command%"
        );
        assert_eq!(
            editor_recipe_from_steam_options("gamemoderun %command%"),
            "gamemoderun %command%"
        );
    }

    #[test]
    fn strip_self_wrappers_keeps_other_literal_tokens() {
        assert_eq!(
            strip_self_wrappers_from_recipe("protonbuddy gamemoderun %command% --skip"),
            "gamemoderun %command% --skip"
        );
        assert_eq!(
            strip_self_wrappers_from_recipe("protonbuddy %command%"),
            "%command%"
        );
        let steam =
            r#"DXVK_CONFIG="dxgi.maxFrameRate = 60" /usr/bin/gamemoderun %command% --label "$1""#;
        assert_eq!(strip_self_wrappers_from_recipe(steam), steam);
        assert_eq!(
            strip_self_wrappers_from_recipe("FOO=1 /usr/bin/protonbuddy-cli mangohud %command%"),
            "FOO=1 mangohud %command%"
        );
    }

    #[test]
    fn expands_env_wrappers_and_args_without_shell() {
        let steam = [
            OsString::from("/opt/proton"),
            OsString::from("run"),
            OsString::from("/games/title.exe"),
        ];
        let expanded = expand_recipe(
            r#"DXVK_ASYNC=1 DXVK_CONFIG="dxgi.maxFrameRate = 60" gamemoderun mangohud %command% --launcher-skip"#,
            &steam,
        )
        .unwrap();

        assert_eq!(
            expanded.env,
            vec![
                ("DXVK_ASYNC".into(), "1".into()),
                ("DXVK_CONFIG".into(), "dxgi.maxFrameRate = 60".into()),
            ]
        );
        assert_eq!(expanded.program, OsString::from("gamemoderun"));
        assert_eq!(
            expanded.args,
            vec![
                OsString::from("mangohud"),
                OsString::from("/opt/proton"),
                OsString::from("run"),
                OsString::from("/games/title.exe"),
                OsString::from("--launcher-skip"),
            ]
        );
    }

    #[test]
    fn strips_outer_protonbuddy_wrapper_to_avoid_reexec_loop() {
        let steam = [
            OsString::from("/opt/proton"),
            OsString::from("run"),
            OsString::from("/games/title.exe"),
        ];
        let expanded = expand_recipe("protonbuddy gamemoderun %command% --skip", &steam).unwrap();
        assert_eq!(expanded.program, OsString::from("gamemoderun"));
        assert_eq!(
            expanded.args,
            vec![
                OsString::from("/opt/proton"),
                OsString::from("run"),
                OsString::from("/games/title.exe"),
                OsString::from("--skip"),
            ]
        );

        let passthrough = expand_recipe("protonbuddy %command%", &steam).unwrap();
        assert_eq!(passthrough.program, OsString::from("/opt/proton"));
        assert_eq!(
            passthrough.args,
            vec![OsString::from("run"), OsString::from("/games/title.exe"),]
        );
    }

    #[test]
    fn empty_recipe_is_passthrough_of_steam_command() {
        let steam = [OsString::from("/opt/proton"), OsString::from("run")];
        let expanded = expand_recipe("", &steam).unwrap();
        assert!(expanded.env.is_empty());
        assert_eq!(expanded.program, OsString::from("/opt/proton"));
        assert_eq!(expanded.args, vec![OsString::from("run")]);
    }

    #[test]
    fn rejects_shell_syntax_in_recipe() {
        let steam = [OsString::from("/opt/proton")];
        let err = expand_recipe("FOO=$(id) %command%", &steam).unwrap_err();
        assert_eq!(err, LaunchError::ShellSyntax);
    }

    #[test]
    fn conflict_ignores_wrapper_steam_string() {
        assert!(!launch_options_conflict(
            "gamemoderun %command%",
            "protonbuddy %command%"
        ));
        assert!(!launch_options_conflict(
            "gamemoderun %command%",
            "gamemoderun %command%"
        ));
        assert!(launch_options_conflict(
            "gamemoderun %command%",
            "mangohud %command%"
        ));
    }

    #[test]
    fn steam_options_prefer_wrapper_when_resolvable() {
        let (steam, active) = steam_options_for_recipe("gamemoderun %command%", true);
        assert!(active);
        assert_eq!(steam, STEAM_WRAPPER_LAUNCH_OPTIONS);

        let (steam, active) = steam_options_for_recipe("gamemoderun %command%", false);
        assert!(!active);
        assert_eq!(steam, "gamemoderun %command%");
    }

    #[test]
    fn install_shim_skips_when_target_is_the_shim_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let binary = bin.join("protonbuddy");
        fs::write(&binary, b"#!/bin/sh\nexit 0\n").unwrap();
        let mut perms = fs::metadata(&binary).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&binary, perms).unwrap();

        let before = fs::read(&binary).unwrap();
        let installed = install_user_shim_at(&binary, &binary).unwrap();
        assert_eq!(installed, binary);
        assert_eq!(fs::read(&binary).unwrap(), before);
    }

    #[test]
    fn install_shim_writes_script_when_target_differs() {
        let tmp = tempfile::TempDir::new().unwrap();
        let target = tmp.path().join("ProtonBuddy.AppImage");
        fs::write(&target, b"appimage").unwrap();
        let shim = tmp.path().join("local-bin").join("protonbuddy");

        install_user_shim_at(&shim, &target).unwrap();
        let script = fs::read_to_string(&shim).unwrap();
        assert!(script.contains("#!/bin/sh"));
        assert!(script.contains(target.to_str().unwrap()));
        assert!(is_executable_file(&shim));
    }

    #[test]
    fn which_finds_executable_without_mutating_process_env() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let shim = bin.join("protonbuddy");
        fs::write(&shim, "#!/bin/sh\nexit 0\n").unwrap();
        let mut perms = fs::metadata(&shim).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&shim, perms).unwrap();

        assert_eq!(which_protonbuddy_in(bin.as_os_str()), Some(shim));
        assert!(which_protonbuddy_in("/definitely/missing").is_none());
    }
}
