use super::{SelectedTool, ToolUnknown, vdf::unique_map};
use crate::steam::context::SteamContext;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Default, Deserialize)]
struct Config {
    #[serde(rename = "Software", alias = "software", default)]
    software: Software,
}
#[derive(Default, Deserialize)]
struct Software {
    #[serde(rename = "Valve", alias = "valve", default)]
    valve: Valve,
}
#[derive(Default, Deserialize)]
struct Valve {
    #[serde(rename = "Steam", alias = "steam", default)]
    steam: Steam,
}
#[derive(Default, Deserialize)]
struct Steam {
    #[serde(rename = "CompatToolMapping", default, deserialize_with = "unique_map")]
    mappings: BTreeMap<String, Mapping>,
}
#[derive(Deserialize)]
struct Mapping {
    name: String,
}
#[derive(Deserialize)]
struct Tools {
    #[serde(deserialize_with = "unique_map")]
    compat_tools: BTreeMap<String, Tool>,
}
#[derive(Deserialize)]
struct Tool {
    display_name: String,
    install_path: PathBuf,
}

pub(super) fn selected_tool(context: &SteamContext, app_id: &str) -> SelectedTool {
    let config = fs::read_to_string(context.installation.root().join("config/config.vdf"));
    let parsed = config
        .ok()
        .and_then(|text| keyvalues_serde::from_str::<Config>(&text).ok());
    let Some(config) = parsed else {
        return SelectedTool::Unknown(ToolUnknown::MappingUnavailable);
    };
    let mappings = config.software.valve.steam.mappings;
    let Some(mapping) = mappings.get(app_id).or_else(|| mappings.get("0")) else {
        return SelectedTool::Unknown(ToolUnknown::MappingUnavailable);
    };
    if mapping.name.is_empty() {
        return SelectedTool::Unknown(ToolUnknown::MappingUnavailable);
    }
    let mut parents = vec![context.installation.root().join("compatibilitytools.d")];
    parents.extend(
        context
            .libraries
            .iter()
            .map(|library| library.id.root.join("steamapps/common")),
    );
    let mut found = Vec::new();
    let mut incomplete = false;
    for parent in parents {
        let entries = match fs::read_dir(parent) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                incomplete = true;
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    incomplete = true;
                    continue;
                }
            };
            match metadata(&entry.path(), &mapping.name) {
                Ok(Some(tool)) => {
                    if !found.contains(&tool) {
                        found.push(tool);
                    }
                }
                Ok(None) => {}
                Err(()) => incomplete = true,
            }
        }
    }
    match found.as_slice() {
        [tool] if !incomplete => tool.clone(),
        [] => SelectedTool::Unknown(ToolUnknown::MetadataUnavailable),
        _ => SelectedTool::Unknown(ToolUnknown::AmbiguousMetadata),
    }
}

fn metadata(directory: &Path, selected: &str) -> Result<Option<SelectedTool>, ()> {
    let text = match fs::read_to_string(directory.join("compatibilitytool.vdf")) {
        Ok(text) => text,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                || error.kind() == std::io::ErrorKind::NotADirectory =>
        {
            return Ok(None);
        }
        Err(_) => return Err(()),
    };
    let tools: Tools = keyvalues_serde::from_str(&text).map_err(|_| ())?;
    let Some(tool) = tools.compat_tools.get(selected) else {
        return Ok(None);
    };
    if tool.display_name.trim().is_empty()
        || tool.install_path.is_absolute()
        || tool
            .install_path
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(());
    }
    let directory = directory
        .join(&tool.install_path)
        .canonicalize()
        .map_err(|_| ())?;
    if !directory.is_dir() {
        return Err(());
    }
    let version = match fs::read_to_string(directory.join("version")) {
        Ok(version) if !version.trim().is_empty() => Some(version.trim().to_owned()),
        Ok(_) | Err(_) => None,
    };
    Ok(Some(SelectedTool::Selected {
        name: selected.to_owned(),
        display_name: tool.display_name.clone(),
        directory,
        version,
    }))
}
