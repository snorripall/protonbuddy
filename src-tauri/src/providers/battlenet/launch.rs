//! Host-side Proton launch for Battle.net titles (no Battle.net UI, no steam://).

use super::discovery::discover;
use crate::providers::LaunchPlan;
use crate::steam::context::SteamContext;
use crate::steam::prefix::{SelectedTool, ToolUnknown};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn plan_launch(uid: &str) -> Result<LaunchPlan, String> {
    let override_compat = crate::settings::load().battlenet_compat_data;
    let games = discover(override_compat.as_deref());
    let game = games
        .into_iter()
        .find(|game| game.uid.eq_ignore_ascii_case(uid))
        .ok_or_else(|| format!("Battle.net game not found: {uid}"))?;

    let context = SteamContext::current()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Steam installation not found".to_string())?;
    let steam_root = context.installation.root().to_path_buf();

    let proton_dir = resolve_proton(&context, game.prefix_steam_app_id.as_deref())?;
    let proton = proton_dir.join("proton");
    if !proton.is_file() {
        return Err(format!("Proton script missing: {}", proton.display()));
    }

    let slr = find_steam_linux_runtime(&context)
        .ok_or_else(|| "SteamLinuxRuntime_4 not found in Steam libraries".to_string())?;
    let wrapper = steam_root.join("steamrt64/steam-launch-wrapper");
    let reaper = steam_root.join("steamrt64/reaper");
    if !wrapper.is_file() || !reaper.is_file() {
        return Err("Steam steam-launch-wrapper/reaper missing under steamrt64".to_string());
    }

    let app_id = game
        .prefix_steam_app_id
        .clone()
        .unwrap_or_else(|| "0".to_string());

    let mut env = BTreeMap::new();
    env.insert(
        "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
        steam_root.to_string_lossy().into_owned(),
    );
    env.insert(
        "STEAM_COMPAT_DATA_PATH".into(),
        game.compat_data.to_string_lossy().into_owned(),
    );
    if std::env::var_os("PROTON_ENABLE_WAYLAND").is_none() {
        env.insert("PROTON_ENABLE_WAYLAND".into(), "1".into());
    }

    let cwd = game
        .exe_path
        .parent()
        .ok_or_else(|| "Game exe has no parent directory".to_string())?
        .to_path_buf();

    // Match the proven host stack: wrapper → reaper → SLR → proton → exe
    let mut args = Vec::new();
    args.push("--".into());
    args.push(reaper.to_string_lossy().into_owned());
    args.push(format!("SteamLaunch AppId={app_id}"));
    args.push("--".into());
    args.push(slr.to_string_lossy().into_owned());
    args.push("--verb=waitforexitandrun".into());
    args.push("--".into());
    args.push(proton.to_string_lossy().into_owned());
    args.push("waitforexitandrun".into());
    args.push(game.exe_path.to_string_lossy().into_owned());

    let log_hint =
        dirs::cache_dir().map(|dir| dir.join("protonbuddy").join("battlenet-launch.log"));

    Ok(LaunchPlan {
        program: wrapper,
        args,
        cwd,
        env,
        exe: game.exe_path,
        display_name: game.name,
        log_hint,
    })
}

pub fn execute_launch(plan: &LaunchPlan) -> Result<(), String> {
    if let Some(log_path) = &plan.log_hint {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
        {
            use std::io::Write;
            let _ = writeln!(
                file,
                "==== launching {} via {} ====",
                plan.display_name,
                plan.command_line()
            );
        }
    }

    let wrappers = launch_wrappers();
    let mut command = if wrappers.is_empty() {
        Command::new(&plan.program)
    } else {
        let mut cmd = Command::new(&wrappers[0]);
        for wrapper in &wrappers[1..] {
            cmd.arg(wrapper);
        }
        cmd.arg(&plan.program);
        cmd
    };
    command.args(&plan.args);
    command.current_dir(&plan.cwd);
    for (key, value) in &plan.env {
        command.env(key, value);
    }
    // Inherit host PROTON_* when set; plan.env only fills defaults.
    for (key, value) in std::env::vars() {
        if key.starts_with("PROTON_") || key.starts_with("DXVK_") {
            command.env(key, value);
        }
    }

    if let Some(log_path) = &plan.log_hint
        && let Ok(file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
    {
        command.stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?));
        command.stderr(Stdio::from(file));
    }

    eprintln!(
        "Starting {} (Proton cold start can take a bit)…",
        plan.display_name
    );
    if let Some(log) = &plan.log_hint {
        eprintln!("log: {}", log.display());
    }

    let status = command
        .spawn()
        .map_err(|e| format!("Failed to spawn launch: {e}"))?
        .wait()
        .map_err(|e| format!("Failed to wait for launch: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Launch exited with status {status} (see log for Proton output)"
        ))
    }
}

/// Fire-and-forget launch for the GPUI UI (does not wait on the game process).
pub fn spawn_launch(plan: &LaunchPlan) -> Result<(), String> {
    let wrappers = launch_wrappers();
    let mut command = if wrappers.is_empty() {
        Command::new(&plan.program)
    } else {
        let mut cmd = Command::new(&wrappers[0]);
        for wrapper in &wrappers[1..] {
            cmd.arg(wrapper);
        }
        cmd.arg(&plan.program);
        cmd
    };
    command.args(&plan.args);
    command.current_dir(&plan.cwd);
    for (key, value) in &plan.env {
        command.env(key, value);
    }
    for (key, value) in std::env::vars() {
        if key.starts_with("PROTON_") || key.starts_with("DXVK_") {
            command.env(key, value);
        }
    }
    if let Some(log_path) = &plan.log_hint {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
        {
            use std::io::Write;
            let mut header = file.try_clone().map_err(|e| e.to_string())?;
            let _ = writeln!(
                header,
                "==== spawning {} via {} ====",
                plan.display_name,
                plan.command_line()
            );
            command.stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?));
            command.stderr(Stdio::from(file));
        } else {
            command.stdout(Stdio::null());
            command.stderr(Stdio::null());
        }
    } else {
        command.stdout(Stdio::null());
        command.stderr(Stdio::null());
    }
    command
        .spawn()
        .map_err(|e| format!("Failed to spawn launch: {e}"))?;
    Ok(())
}

fn launch_wrappers() -> Vec<PathBuf> {
    let mut wrappers = Vec::new();
    if which("mangohud").is_some() {
        wrappers.push(PathBuf::from("mangohud"));
    }
    if which("game-performance").is_some() {
        wrappers.push(PathBuf::from("game-performance"));
    } else if which("gamemoderun").is_some() {
        wrappers.push(PathBuf::from("gamemoderun"));
    }
    wrappers
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let candidate = dir.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

fn resolve_proton(context: &SteamContext, prefix_app_id: Option<&str>) -> Result<PathBuf, String> {
    if let Some(app_id) = prefix_app_id {
        match crate::steam::prefix::selected_tool_for_app(context, app_id) {
            SelectedTool::Selected { directory, .. } => return Ok(directory),
            SelectedTool::Unknown(ToolUnknown::MappingUnavailable)
            | SelectedTool::Unknown(ToolUnknown::MetadataUnavailable)
            | SelectedTool::Unknown(ToolUnknown::AmbiguousMetadata) => {}
        }
    }

    // Prefer an explicit absolute settings override when it points at a real tool.
    // Empty/relative values must not resolve against cwd (e.g. a stray ./proton).
    let settings = crate::settings::load();
    let configured = settings.proton_prefix.trim();
    if !configured.is_empty() {
        let configured = PathBuf::from(configured);
        if configured.is_absolute() && configured.join("proton").is_file() {
            return Ok(configured);
        }
    }

    let mut search_roots = vec![context.installation.root().join("compatibilitytools.d")];
    for library in &context.libraries {
        search_roots.push(library.id.root.join("steamapps/common"));
    }
    let mut ge_candidates = Vec::new();
    for root in search_roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.join("proton").is_file()
                && (name.starts_with("GE-Proton") || name.contains("Proton"))
            {
                ge_candidates.push((name, path));
            }
        }
    }
    ge_candidates.sort_by(|a, b| b.0.cmp(&a.0));
    ge_candidates
        .into_iter()
        .map(|(_, path)| path)
        .next()
        .ok_or_else(|| "No Proton compatibility tool found".to_string())
}

fn find_steam_linux_runtime(context: &SteamContext) -> Option<PathBuf> {
    let mut roots = vec![context.installation.root().join("steamapps/common")];
    for library in &context.libraries {
        roots.push(library.id.root.join("steamapps/common"));
    }
    for root in roots {
        for name in ["SteamLinuxRuntime_4", "SteamLinuxRuntime_sniper"] {
            let entry = root.join(name).join("_v2-entry-point");
            if entry.is_file() {
                return Some(entry);
            }
        }
    }
    None
}
