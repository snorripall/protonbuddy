use super::AppView;
use gpui::{Context, Window, div, prelude::*, px, rgb};
use gpui_component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::DialogButtonProps,
};
use protonbuddy_lib::update::{
    AttohttpcUpdateHttp, InstallChannel, UpdateOffer, apply_appimage_update, check_for_update,
    detect_channel, updates_cache_dir,
};
use std::path::PathBuf;
use std::process::Command;

/// Opaque panel fill so dialog copy stays readable over the 85% black scrim.
fn dialog_panel_bg() -> gpui::Hsla {
    rgb(0x1a1b1f).into()
}

fn channel_notify_hint(channel: &InstallChannel) -> &'static str {
    match channel {
        InstallChannel::Snap => {
            "This install is managed by Snap. Use your store or `snap refresh` to update."
        }
        InstallChannel::Flatpak => {
            "This install is managed by Flatpak. Use your store or `flatpak update` to update."
        }
        InstallChannel::SystemPackage => {
            "This install looks package-managed. Update via your package manager or the release page."
        }
        InstallChannel::Bare { .. } => {
            "This build cannot self-update. Download the new release from GitHub."
        }
        InstallChannel::AppImage { .. } => {
            "ProtonBuddy can download and replace this AppImage after you choose Update."
        }
    }
}

impl AppView {
    /// Kick off a non-blocking GitHub Releases check after the consent chain finishes.
    ///
    /// Soft-fails offline / on API errors (tracing only, no dialog). Never downloads
    /// until the user chooses Update in the prompt.
    pub(super) fn maybe_start_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_update_check(false, window, cx);
    }

    /// Manual Settings "Check now" — still soft-fails offline; may prompt even when
    /// the automatic toggle is off or this version was previously skipped.
    pub(super) fn check_for_updates_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_update_check(true, window, cx);
    }

    pub(super) fn set_check_for_updates(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.check_for_updates = enabled;
        self.persist_settings_now(cx);
    }

    fn start_update_check(&mut self, manual: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_loaded {
            return;
        }
        if !manual && !self.settings.check_for_updates {
            return;
        }
        if !manual && self.update_check_started {
            return;
        }
        if !manual {
            self.update_check_started = true;
        }

        if manual {
            self.update_status = Some("Checking for updates…".to_string());
            cx.notify();
        }

        let skipped = self.settings.skipped_update_version.clone();
        // Capture window for dialog open after background work; spawn_in keeps it alive.
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let channel = detect_channel();
                    let http = AttohttpcUpdateHttp;
                    check_for_update(&http, env!("CARGO_PKG_VERSION"), channel)
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(None) => {
                        if manual {
                            view.update_status = Some("You're up to date.".to_string());
                            cx.notify();
                        }
                    }
                    Ok(Some(offer)) => {
                        let latest = offer.latest.to_string();
                        if !manual {
                            if skipped.as_ref() == Some(&latest) {
                                tracing::debug!(
                                    %latest,
                                    "Skipping update prompt; version previously skipped"
                                );
                                return;
                            }
                            // A newer remote than a previously skipped release — clear stale skip.
                            if skipped.is_some() {
                                view.settings.skipped_update_version = None;
                                view.persist_settings_now(cx);
                            }
                        }
                        if manual {
                            view.update_status = Some(format!("Update available: {}", offer.tag));
                            cx.notify();
                        }
                        view.open_update_available_dialog(offer, window, cx);
                    }
                    Err(error) => {
                        // Soft-fail: network blips / rate limits must not nag.
                        tracing::debug!(%error, "Update check failed");
                        if manual {
                            view.update_status =
                                Some("Could not check for updates right now.".to_string());
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn open_update_available_dialog(
        &mut self,
        offer: UpdateOffer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Retain the offer so "View release notes" can close the dialog without
        // losing Update / Not now / Skip — leaving notes reopens this prompt.
        self.pending_update_offer = Some(offer.clone());
        let can_apply = offer.channel.can_self_update();
        let current = offer.current.to_string();
        let latest = offer.latest.to_string();
        let tag = offer.tag.clone();
        let release_url = offer.release_url.clone();
        let hint = channel_notify_hint(&offer.channel);
        let view = cx.weak_entity();

        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, _, _cx| {
                let view_ok = view.clone();
                let view_cancel = view.clone();
                let view_skip = view.clone();
                let offer_ok = offer.clone();
                let latest_skip = latest.clone();
                let release_for_notes = release_url.clone();

                dialog
                    .title("Update available")
                    .bg(dialog_panel_bg())
                    .w(px(520.))
                    .child(div().text_sm().child(format!(
                        "ProtonBuddy {latest} is available (you have {current})."
                    )))
                    .child(
                        div().text_sm().child(
                            "Updates are published on GitHub Releases with SHA-256 checksums.",
                        ),
                    )
                    .child(div().text_sm().child(hint))
                    .child(
                        Button::new("update-release-notes")
                            .ghost()
                            .label(format!("View release notes ({tag})"))
                            .on_click({
                                let view_notes = view.clone();
                                let url = release_for_notes;
                                let tag_for_notes = tag.clone();
                                move |_, window, cx| {
                                    // Only open in-app notes when this build already
                                    // ships copy for `tag`; otherwise the GitHub page
                                    // is the source of truth for the newer release.
                                    let opened = view_notes
                                        .update(cx, |this, cx| {
                                            this.try_open_release_notes_for_tag(
                                                &tag_for_notes,
                                                window,
                                                cx,
                                            )
                                        })
                                        .unwrap_or(false);
                                    if opened {
                                        window.close_dialog(cx);
                                    } else {
                                        cx.open_url(&url);
                                    }
                                }
                            }),
                    )
                    .button_props(
                        DialogButtonProps::default()
                            .ok_text(if can_apply {
                                "Update"
                            } else {
                                "Open release page"
                            })
                            .cancel_text("Not now"),
                    )
                    .footer({
                        let view_skip = view_skip.clone();
                        let latest_skip = latest_skip.clone();
                        move |ok, cancel, window, cx| {
                            let skip = Button::new("skip-this-version")
                                .ghost()
                                .label("Skip this version")
                                .on_click({
                                    let view_skip = view_skip.clone();
                                    let latest_skip = latest_skip.clone();
                                    move |_, window, cx| {
                                        let _ = view_skip.update(cx, |this, cx| {
                                            this.skip_update_version(latest_skip.clone(), cx);
                                        });
                                        window.close_dialog(cx);
                                    }
                                });
                            vec![skip.into_any_element(), cancel(window, cx), ok(window, cx)]
                        }
                    })
                    .overlay_closable(false)
                    .close_button(false)
                    .keyboard(false)
                    .on_ok(move |_, window, cx| {
                        view_ok
                            .update(cx, |this, cx| {
                                this.pending_update_offer = None;
                                this.handle_update_accepted(offer_ok.clone(), window, cx);
                            })
                            .is_ok()
                    })
                    .on_cancel(move |_, _, cx| {
                        view_cancel
                            .update(cx, |this, cx| {
                                this.pending_update_offer = None;
                                cx.notify();
                            })
                            .is_ok()
                    })
            });
        });
    }

    fn skip_update_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.pending_update_offer = None;
        self.settings.skipped_update_version = Some(version);
        self.persist_settings_now(cx);
        self.update_status = Some("This version will be skipped.".to_string());
        cx.notify();
    }

    fn handle_update_accepted(
        &mut self,
        offer: UpdateOffer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if offer.channel.can_self_update() {
            let Some(target) = offer.channel.apply_target().map(PathBuf::from) else {
                self.open_notify_only_followup(&offer, window, cx);
                return;
            };
            self.begin_appimage_apply(offer, target, window, cx);
        } else {
            self.open_notify_only_followup(&offer, window, cx);
        }
    }

    fn open_notify_only_followup(
        &mut self,
        offer: &UpdateOffer,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.open_url(&offer.release_url);
        self.update_status = Some(format!(
            "Opened release page for {}. {}",
            offer.tag,
            channel_notify_hint(&offer.channel)
        ));
        cx.notify();
    }

    fn begin_appimage_apply(
        &mut self,
        offer: UpdateOffer,
        appimage_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_status = Some(format!("Downloading {}…", offer.tag));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let apply_result = cx
                .background_executor()
                .spawn(async move {
                    let http = AttohttpcUpdateHttp;
                    let cache = updates_cache_dir()?;
                    apply_appimage_update(&http, &offer, &appimage_path, &cache)?;
                    Ok::<_, protonbuddy_lib::update::UpdateError>((offer, appimage_path))
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| match apply_result {
                Ok((offer, path)) => {
                    view.update_status =
                        Some(format!("{} installed. Restart to use it.", offer.tag));
                    cx.notify();
                    view.open_restart_dialog(path, window, cx);
                }
                Err(error) => {
                    tracing::warn!(%error, "AppImage update apply failed");
                    view.update_status =
                        Some("Update failed; still running the current version.".to_string());
                    cx.notify();
                    view.open_update_error_dialog(&error.to_string(), window, cx);
                }
            });
        })
        .detach();
    }

    fn open_restart_dialog(
        &self,
        appimage_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, _, _cx| {
                let view_ok = view.clone();
                let view_cancel = view.clone();
                let path_ok = appimage_path.clone();
                dialog
                    .title("Restart to finish update?")
                    .bg(dialog_panel_bg())
                    .w(px(480.))
                    .child(
                        div().text_sm().child(
                            "The new AppImage is ready. Restart ProtonBuddy now to launch it, or keep using this session and restart later.",
                        ),
                    )
                    .button_props(
                        DialogButtonProps::default()
                            .ok_text("Restart now")
                            .cancel_text("Later"),
                    )
                    .confirm()
                    .keyboard(false)
                    .on_ok(move |_, _, cx| {
                        view_ok
                            .update(cx, |this, cx| {
                                this.restart_appimage(&path_ok, cx);
                            })
                            .is_ok()
                    })
                    .on_cancel(move |_, _, cx| {
                        view_cancel
                            .update(cx, |this, cx| {
                                this.update_status = Some(
                                    "Update ready. Restart ProtonBuddy when convenient."
                                        .to_string(),
                                );
                                cx.notify();
                            })
                            .is_ok()
                    })
            });
        });
    }

    fn open_update_error_dialog(&self, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let body =
            format!("Could not apply the update ({message}). Your current version is unchanged.");
        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, _, _cx| {
                dialog
                    .title("Update failed")
                    .bg(dialog_panel_bg())
                    .w(px(480.))
                    .child(div().text_sm().child(body.clone()))
                    .button_props(DialogButtonProps::default().ok_text("OK"))
                    .alert()
                    .keyboard(false)
            });
        });
    }

    fn restart_appimage(&mut self, appimage_path: &PathBuf, cx: &mut Context<Self>) {
        match Command::new(appimage_path).spawn() {
            Ok(_) => {
                // New process started; exit this session cleanly.
                cx.quit();
            }
            Err(error) => {
                tracing::error!(%error, "Failed to restart updated AppImage");
                self.update_status = Some(
                    "Update installed, but restart failed. Quit and reopen ProtonBuddy."
                        .to_string(),
                );
                cx.notify();
            }
        }
    }
}
