mod actions;
mod details;
mod view;

use gpui::{Context, Render, Window, prelude::*};
use protonbuddy_lib::{
    dlss::{
        DlssFeature, DlssInfo,
        gpu::{self, GpuProfile},
        presentation::{self, ReleaseChoice},
        swap::{SwapInspection, SwapManager},
    },
    models::Game,
};
use std::sync::Arc;

pub(super) struct DlssSave {
    game: Game,
    choices: Vec<ReleaseChoice>,
    manager: Arc<SwapManager>,
}

impl DlssSave {
    pub(super) fn apply(self) -> Result<(), String> {
        for choice in self.choices {
            self.manager
                .install_feature(&self.game, choice.feature, &choice.package_id)
                .map_err(|error| format!("{}: {error}", choice.feature.label()))?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct DlssUpdated {
    pub game_id: String,
    pub info: DlssInfo,
}

pub struct DlssPanel {
    game: Game,
    info: DlssInfo,
    gpu: Option<GpuProfile>,
    choices: Vec<ReleaseChoice>,
    inspection: Option<SwapInspection>,
    manager: Option<Arc<SwapManager>>,
    feature: DlssFeature,
    selections: Vec<ReleaseChoice>,
    downloading: Option<ReleaseChoice>,
    loading: bool,
    busy: bool,
    details_open: bool,
    error: Option<String>,
    message: Option<String>,
}

impl DlssPanel {
    pub fn new(game: Game, cx: &mut Context<Self>) -> Self {
        let info = game.dlss.clone().unwrap_or_default();
        let mut panel = Self {
            game,
            info,
            gpu: None,
            choices: Vec::new(),
            inspection: None,
            manager: None,
            feature: DlssFeature::SuperResolution,
            selections: Vec::new(),
            downloading: None,
            loading: true,
            busy: false,
            details_open: false,
            error: None,
            message: None,
        };
        panel.reload(cx);
        panel
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let game = self.game.clone();
        let manager = self.manager.clone();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let (gpu, result) = cx
                .background_executor()
                .spawn(async move {
                    let gpu = gpu::detect();
                    let result = manager
                        .map_or_else(|| SwapManager::new().map(Arc::new), Ok)
                        .and_then(|manager| {
                            Ok((manager.inspect(&game)?, presentation::choices()?, manager))
                        });
                    (gpu, result)
                })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.loading = false;
                panel.gpu = Some(gpu);
                match result {
                    Ok((inspection, choices, manager)) => {
                        panel.info.scan = inspection.dlss.scan;
                        panel.info.libraries.clone_from(&inspection.dlss.libraries);
                        panel.inspection = Some(inspection);
                        panel.manager = Some(manager);
                        panel.choices = choices;
                        let message = panel.message.clone();
                        panel.select_feature(panel.feature, cx);
                        panel.message = message;
                        cx.emit(DlssUpdated {
                            game_id: panel.game.id.clone(),
                            info: panel.info.clone(),
                        });
                    }
                    Err(error) => panel.error = Some(error.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "DLSS view closed during scan");
            }
        })
        .detach();
    }

    fn select_feature(&mut self, feature: DlssFeature, cx: &mut Context<Self>) {
        self.feature = feature;
        cx.notify();
    }

    fn selected_choice(&self) -> Option<&ReleaseChoice> {
        self.downloading
            .as_ref()
            .filter(|choice| choice.feature == self.feature)
            .or_else(|| {
                self.selections
                    .iter()
                    .find(|choice| choice.feature == self.feature)
            })
            .or_else(|| {
                self.choices.iter().find(|choice| {
                    choice.feature == self.feature && choice.is_installed(&self.info)
                })
            })
    }

    fn management(
        &self,
    ) -> impl Iterator<Item = &protonbuddy_lib::dlss::swap::CandidateManagement> {
        self.inspection.iter().flat_map(|inspection| {
            inspection.management.iter().filter(|entry| {
                inspection.inventory.libraries.iter().any(|library| {
                    library.id == entry.candidate
                        && library.component == presentation::component(self.feature)
                })
            })
        })
    }

    pub(super) fn is_busy(&self) -> bool {
        self.busy
    }

    pub(super) fn begin_save(&mut self, cx: &mut Context<Self>) -> Option<DlssSave> {
        if self.selections.is_empty() {
            return None;
        }
        let manager = self.manager.clone()?;
        self.busy = true;
        self.message =
            Some("Installing selected DLSS releases into all matching copies...".to_owned());
        cx.notify();
        Some(DlssSave {
            game: self.game.clone(),
            choices: self.selections.clone(),
            manager,
        })
    }

    pub(super) fn finish_save(&mut self, saved: bool, cx: &mut Context<Self>) {
        self.busy = false;
        if saved {
            self.selections.clear();
        }
        self.message = None;
        self.reload(cx);
    }

    pub fn sync_saved_settings(&mut self, info: &DlssInfo, cx: &mut Context<Self>) {
        self.info.mode = info.mode;
        self.info.super_resolution = info.super_resolution;
        self.info.frame_generation = info.frame_generation;
        self.info.ray_reconstruction = info.ray_reconstruction;
        self.info.settings_source.clone_from(&info.settings_source);
        cx.notify();
    }
}

impl gpui::EventEmitter<DlssUpdated> for DlssPanel {}

impl Render for DlssPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_panel(cx)
    }
}
