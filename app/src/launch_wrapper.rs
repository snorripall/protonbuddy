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

/// Expand a stored launch recipe around Steam's already-substituted command argv.
///
/// `steam_command` is everything Steam placed after `protonbuddy` once `%command%`
/// was replaced (Proton, game exe, Steam's own args).
pub fn expand_recipe(
    recipe: &str,
    steam_command: &[impl AsRef<OsStr>],
) -> Result<ExpandedLaunch, LaunchError> {
    let recipe = recipe.trim();
    let recipe = if recipe.is_empty() {
        "%command%"
    } else {
        recipe
    };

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
            TokenKind::Wrapper(name) => wrappers.push(OsString::from(name)),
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
        Some(app_id) => load_stored_recipe(&app_id)?.filter(|r| !r.trim().is_empty()),
        None => None,
    };

    let expanded = match recipe.as_deref() {
        Some(recipe) if !is_wrapper_launch_options(recipe) => {
            expand_recipe(recipe, steam_command).unwrap_or_else(|err| {
                tracing::warn!(
                    "stored launch recipe could not be expanded ({err}); passing Steam command through"
                );
                passthrough(steam_command)
            })
        }
        _ => passthrough(steam_command),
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

/// Install or refresh `~/.local/bin/protonbuddy` so Steam can resolve the wrapper.
pub fn install_user_shim() -> Result<PathBuf, String> {
    let target = wrapper_target_exe()?;
    let shim = user_shim_path()?;
    let bin_dir = shim
        .parent()
        .ok_or_else(|| "shim path has no parent".to_string())?;
    fs::create_dir_all(bin_dir)
        .map_err(|e| format!("failed to create {}: {e}", bin_dir.display()))?;

    let script = format!(
        "#!/bin/sh\n# ProtonBuddy Steam launch wrapper shim.\nexec {target} \"$@\"\n",
        target = shell_single_quote(&target)
    );

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true).mode(0o755);
    let mut file = opts
        .open(&shim)
        .map_err(|e| format!("failed to write {}: {e}", shim.display()))?;
    file.write_all(script.as_bytes())
        .map_err(|e| format!("failed to write {}: {e}", shim.display()))?;
    file.sync_all()
        .map_err(|e| format!("failed to sync {}: {e}", shim.display()))?;
    Ok(shim)
}

/// Whether `protonbuddy` resolves on PATH (Steam needs this for the stable string).
pub fn protonbuddy_resolvable_on_path() -> bool {
    which_protonbuddy().is_some()
}

fn which_protonbuddy() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| {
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

/// Persist the recipe locally (caller) then write Steam's LaunchOptions.
///
/// Prefers the stable wrapper string when `protonbuddy` is resolvable; otherwise
/// falls back to writing the full recipe so launches are not bricked.
pub fn choose_steam_launch_options(recipe: &str) -> PublishOutcome {
    let shim_result = install_user_shim();
    let shim_path = shim_result.as_ref().ok().cloned();
    let shim_error = shim_result.err();

    if protonbuddy_resolvable_on_path() {
        PublishOutcome {
            steam_launch_options: STEAM_WRAPPER_LAUNCH_OPTIONS.to_string(),
            wrapper_active: true,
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
        let steam = if recipe.trim().is_empty() {
            "%command%".to_string()
        } else {
            recipe.to_string()
        };
        PublishOutcome {
            steam_launch_options: steam,
            wrapper_active: false,
            shim_path,
            warning: Some(warning),
        }
    }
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
    fn choose_steam_options_prefers_wrapper_when_path_has_shim() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let shim = bin.join("protonbuddy");
        fs::write(&shim, "#!/bin/sh\nexit 0\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&shim).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&shim, perms).unwrap();

        let old_path = std::env::var_os("PATH");
        let old_home = std::env::var_os("HOME");
        // SAFETY: test-only PATH/HOME mutation, restored below.
        unsafe {
            std::env::set_var("PATH", &bin);
            std::env::set_var("HOME", tmp.path());
        }

        let outcome = choose_steam_launch_options("gamemoderun %command%");
        assert!(outcome.wrapper_active);
        assert_eq!(outcome.steam_launch_options, STEAM_WRAPPER_LAUNCH_OPTIONS);

        unsafe {
            match old_path {
                Some(v) => std::env::set_var("PATH", v),
                None => std::env::remove_var("PATH"),
            }
            match old_home {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
        }
    }
}
