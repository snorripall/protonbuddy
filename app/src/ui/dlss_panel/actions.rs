use super::DlssPanel;
use crate::ui::components::{dialog_body, style_dialog_w, DIALOG_WIDTH_STANDARD};
use gpui::{Context, ParentElement, Window};
use gpui_component::{WindowExt, dialog::DialogButtonProps};

impl DlssPanel {
    pub(super) fn select_release(&mut self, package_id: &str, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let Some(choice) = self
            .choices
            .iter()
            .find(|choice| choice.package_id == package_id)
            .cloned()
        else {
            return;
        };
        let Some(manager) = self.manager.clone() else {
            return;
        };
        self.message = Some(format!(
            "Downloading and verifying {}...",
            choice.generation.label(),
        ));
        let package = choice.package_id.clone();
        self.downloading = Some(choice.clone());
        self.busy = true;
        self.error = None;
        cx.notify();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { manager.download_release(&package) })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.busy = false;
                panel.downloading = None;
                panel.message = None;
                match result {
                    Ok(()) => {
                        panel
                            .selections
                            .retain(|pending| pending.feature != choice.feature);
                        panel.message = Some(format!(
                            "{} is ready. Save to apply it to all matching DLL copies.",
                            choice.generation.label(),
                        ));
                        panel.selections.push(choice);
                    }
                    Err(error) => panel.error = Some(error.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "DLSS view closed during download");
            }
        })
        .detach();
    }

    pub(super) fn confirm_restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let feature = self.feature;
        let this = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let this = this.clone();
            style_dialog_w(dialog, DIALOG_WIDTH_STANDARD, cx)
                .title("Restore original DLSS libraries?")
                .child(dialog_body(format!(
                    "Close the game first. Restore all managed {} copies to their original bytes and permissions.",
                    feature.label(),
                )))
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Restore")
                        .cancel_text("Cancel"),
                )
                .confirm()
                .on_ok(move |_, _, cx| {
                    this.update(cx, |panel, cx| {
                        panel.restore_feature(feature, cx);
                    })
                    .is_ok()
                })
        });
    }

    fn restore_feature(
        &mut self,
        feature: protonbuddy_lib::dlss::DlssFeature,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let game = self.game.clone();
        let Some(manager) = self.manager.clone() else {
            return;
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    manager
                        .restore_feature(&game, feature)
                        .map_err(|error| error.to_string())
                })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.busy = false;
                panel.reload(cx);
                match result {
                    Ok(count) => {
                        panel.selections.retain(|choice| choice.feature != feature);
                        panel.message = Some(format!("Restored {count} original DLL copies."));
                    }
                    Err(error) => panel.error = Some(error),
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "DLSS view closed during operation");
            }
        })
        .detach();
    }
}
