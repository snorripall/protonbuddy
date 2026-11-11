use super::*;
use crate::upscaling::launch_options::{owned_rule, read_launch};
use validation::{beside, bind};

/// Plan only after actual package validation and fresh game/account inspection.
/// Native DLLs are read and bound, never replaced. No live files are written.
/// # Errors
/// Refuses wrong executable/input, stale context, collisions, unknown prerequisites,
/// source drift, online profiles and unsupported backend/hardware combinations.
pub fn plan(
    root: &AnchoredRoot,
    package: &ValidatedPackage,
    selection: &GameSelection<'_>,
    request: &RecipeRequest,
) -> Result<RecipePlan, UpscalingError> {
    let mut result = prerequisites(root, selection, request)?;
    let payloads = bundle::payloads(package)?;
    let pinned = bundle::pinned()?;
    let loader_file = format!("{}.dll", String::from(result.loader.clone()));
    let mut names = vec![
        "OptiScaler.dll",
        "OptiScaler.ini",
        "LICENSE",
        "!! README_EXTRACT ALL FILES TO GAME FOLDER !!.txt",
    ];
    for notice in &pinned.licenses {
        if notice.supplemental.is_none() {
            names.push(&notice.path);
        }
    }
    match request.api {
        GraphicsApi::Dx11 => {}
        GraphicsApi::Dx12 => {
            names.extend([
                "amd_fidelityfx_dx12.dll",
                "amd_fidelityfx_upscaler_dx12.dll",
            ]);
        }
        GraphicsApi::Vulkan => names.push("amd_fidelityfx_vk.dll"),
    }
    if request.frame_generation == FrameGeneration::ExistingFsr {
        names.push("amd_fidelityfx_framegeneration_dx12.dll");
    }
    for name in names {
        let destination = if name == "OptiScaler.dll" {
            &loader_file
        } else {
            name
        };
        let path = beside(&request.executable, destination)?;
        match bind(root, &path, true, &mut result.bindings) {
            Ok(_) => {}
            Err(error) => {
                if name.starts_with("Licenses/") {
                    let parent = beside(&request.executable, "Licenses")?;
                    bind(root, &parent, true, &mut result.bindings)?;
                    if !result.directories.contains(&parent) {
                        result.directories.push(parent);
                    }
                } else {
                    return Err(error);
                }
            }
        }
        let bytes = if name == "OptiScaler.ini" {
            configuration::encode(&result.effective)
        } else {
            payloads.get(name).ok_or(UpscalingError::Integrity)?.clone()
        };
        let role = if name == "OptiScaler.dll" {
            GameEntryRole::MiddlewareProxy
        } else if name == "OptiScaler.ini" {
            GameEntryRole::MiddlewareConfiguration
        } else if name == "LICENSE" || name.starts_with("Licenses/") {
            GameEntryRole::License
        } else if name.ends_with(".dll") {
            GameEntryRole::Provider
        } else {
            GameEntryRole::Data
        };
        result.files.push(RecipeFile {
            relative_path: path,
            role,
            bytes,
        });
    }
    result.revalidate(root, selection)?;
    Ok(result)
}

/// Inspect real inputs and account ownership before acquiring a package.
/// This is eligibility only, not a deployable plan or package-integrity claim.
/// # Errors
/// Refuses structural, policy, executable, input, proxy and account conflicts.
pub fn inspect_prerequisites(
    root: &AnchoredRoot,
    selection: &GameSelection<'_>,
    request: &RecipeRequest,
) -> Result<CompatibilityDecision, UpscalingError> {
    Ok(prerequisites(root, selection, request)?.decision)
}

fn prerequisites(
    root: &AnchoredRoot,
    selection: &GameSelection<'_>,
    request: &RecipeRequest,
) -> Result<RecipePlan, UpscalingError> {
    validation::registered_game(root, selection)?;
    let decision = validation::decision(root, request)?;
    let mut effective = effective_configuration(
        request.input,
        request.output,
        request.api,
        request.backend,
        request.frame_generation,
    )?;
    let mut bindings = Vec::new();
    let exe = bind(root, &request.executable, false, &mut bindings)?;
    let process = validation::executable(&exe, &request.executable)?;
    let kind = match request.input {
        Upscaler::Dlss => ComponentKind::DlssSuperResolution,
        Upscaler::Fsr => ComponentKind::FsrMonolithicApi,
    };
    validation::native_input(
        root,
        &request.native_input,
        kind,
        request.api,
        &mut bindings,
    )?;
    match (request.frame_generation, &request.fg_input) {
        (FrameGeneration::Disabled, None) => {}
        (FrameGeneration::ExistingFsr, Some(path)) => {
            validation::native_input(
                root,
                path,
                ComponentKind::FsrFrameGenerationProvider,
                request.api,
                &mut bindings,
            )?;
            let loader = beside(path, "amd_fidelityfx_loader_dx12.dll")?;
            validation::native_input(
                root,
                &loader,
                ComponentKind::FsrLoader,
                request.api,
                &mut bindings,
            )?;
        }
        (FrameGeneration::Disabled, Some(_)) | (FrameGeneration::ExistingFsr, None) => {
            return Err(UpscalingError::InvalidComponent);
        }
    }
    let loader_file = decision
        .settings
        .loader
        .as_deref()
        .ok_or(UpscalingError::Incompatible)?;
    let loader = match loader_file {
        "dxgi.dll" => LoaderName::try_from("dxgi".to_owned())?,
        "winmm.dll" => LoaderName::try_from("winmm".to_owned())?,
        _ => return Err(UpscalingError::Incompatible),
    };
    // Other installed proxies and implicit plugin directories are ambiguous.
    for name in [
        "dxgi.dll",
        "winmm.dll",
        "version.dll",
        "OptiScaler.dll",
        "OptiScaler.ini",
        "OptiScaler",
        "OptiScaler-disabled-plugins",
    ] {
        bind(
            root,
            &beside(&request.executable, name)?,
            true,
            &mut bindings,
        )?;
    }
    if root.identity().app_id == 673130 {
        set(&mut effective, "OptiFG", "HUDFix", "true")?;
    }
    set(
        &mut effective,
        "ProcessFilter",
        "TargetProcessName",
        &process,
    )?;
    let launch = read_launch(selection.steam, root.identity().app_id, selection.account)
        .map_err(|_| UpscalingError::InvalidInput)?;
    let wine_before =
        owned_rule(launch.text(), &loader).map_err(|_| UpscalingError::InvalidInput)?;
    let result = RecipePlan {
        installation: root.identity().clone(),
        selection: RecipeSelection {
            input: request.input,
            output: request.output,
            api: request.api,
            backend: request.backend,
            frame_generation: request.frame_generation,
        },
        files: Vec::new(),
        bindings,
        directories: Vec::new(),
        launch,
        loader,
        wine_before,
        decision,
        effective,
    };
    result.revalidate(root, selection)?;
    Ok(result)
}

fn set(
    values: &mut BTreeMap<String, BTreeMap<String, String>>,
    section: &str,
    key: &str,
    value: &str,
) -> Result<(), UpscalingError> {
    *values
        .get_mut(section)
        .and_then(|keys| keys.get_mut(key))
        .ok_or(UpscalingError::Integrity)? = value.to_owned();
    Ok(())
}
