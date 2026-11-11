use super::*;

impl GameEditView {
    pub(in crate::ui::game_edit_view) fn add_override(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.bottom_available(cx) || !self.current_snapshot(&self.bottom.snapshot) {
            return;
        }
        let (Some(key), Some(value)) = (self.bottom.key.clone(), self.bottom.value.clone()) else {
            return;
        };
        let key_text = key.read(cx).value().to_string();
        let value_text = value.read(cx).value().to_string();
        let category = self.bottom.add_kind;
        let raw = match command::draft(category, &key_text, &value_text) {
            Ok(raw) => raw,
            Err(error) => {
                self.bottom.draft_error = Some(error);
                cx.notify();
                return;
            }
        };
        if category == OverrideKind::Env {
            let key_text = key_text.trim_matches([' ', '\t']);
            if self.bottom.snapshot.tokens().iter().any(
                |token| matches!(&token.kind, TokenKind::Assignment { key, .. } if key == key_text),
            ) {
                self.bottom.draft_error = Some(format!(
                    "{key_text} already has an assignment. Remove its manual override before adding another; managed entries belong to the controls above."
                ));
                cx.notify();
                return;
            }
            if PRESET_ENV_VARS.contains(&raw.as_str())
                || (key_text == "DXVK_CONFIG" && value_text.contains("dxgi.maxDeviceMemory"))
            {
                self.bottom.draft_error =
                    Some("Use the booster or reported VRAM control for managed parameters.".into());
                cx.notify();
                return;
            }
        }
        if category == OverrideKind::Wrapper && PRESET_WRAPPERS.contains(&raw.as_str()) {
            self.bottom.draft_error =
                Some("Use the GameMode booster control for gamemoderun.".into());
            cx.notify();
            return;
        }
        let text = command::insert(self.bottom.snapshot.text(), category, &raw);
        match category {
            OverrideKind::Env => {
                let Some((key, value)) = raw.split_once('=') else {
                    return;
                };
                self.custom_env_vars.push(EnvVarEntry {
                    key: key.into(),
                    value: value.into(),
                });
            }
            OverrideKind::Wrapper => self.custom_wrappers.push(raw),
            OverrideKind::Argument => self.custom_args.push(raw),
        }
        self.retain_bottom_text(text);
        self.bottom.draft_error = None;
        key.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        value.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }
    pub(in crate::ui::game_edit_view) fn remove_override(
        &mut self,
        id: RowId,
        expected: Rc<CommandSnapshot>,
        cx: &mut Context<Self>,
    ) {
        if !self.bottom_available(cx) || !self.current_snapshot(&expected) {
            return;
        }
        let row_words: Vec<_> = match id.kind {
            OverrideKind::Env => self
                .custom_env_vars
                .iter()
                .map(|entry| {
                    usize::from(
                        !PRESET_ENV_VARS
                            .contains(&format!("{}={}", entry.key, entry.value).as_str()),
                    )
                })
                .collect(),
            OverrideKind::Wrapper => self
                .custom_wrappers
                .iter()
                .map(|raw| {
                    if PRESET_WRAPPERS.contains(&raw.as_str()) {
                        0
                    } else {
                        params::launch_option_tokens(raw).len()
                    }
                })
                .collect(),
            OverrideKind::Argument => self
                .custom_args
                .iter()
                .map(|raw| params::launch_option_tokens(raw).len())
                .collect(),
        };
        let mut retained_env = None;
        if id.kind == OverrideKind::Env {
            let Some(entry) = self.custom_env_vars.get(id.index) else {
                return;
            };
            if command::managed_env(entry) {
                return;
            }
            if entry.key == "DXVK_CONFIG" {
                let limit = params::vram::reported_limit_mb(&self.custom_env_vars);
                let mut managed = Vec::new();
                params::vram::set_reported_limit_mb(&mut managed, limit);
                retained_env = managed.pop();
            }
        }
        let replacement = retained_env
            .as_ref()
            .map(|entry| format!("{}={}", entry.key, entry.value))
            .unwrap_or_default();
        let Some(text) = command::replace_row(expected.text(), id, &row_words, &replacement) else {
            return;
        };
        match id.kind {
            OverrideKind::Env => match retained_env {
                Some(entry) => self.custom_env_vars[id.index] = entry,
                None => {
                    self.custom_env_vars.remove(id.index);
                }
            },
            OverrideKind::Wrapper => {
                self.custom_wrappers.remove(id.index);
            }
            OverrideKind::Argument => {
                self.custom_args.remove(id.index);
            }
        }
        self.retain_bottom_text(text);
        cx.notify();
    }
}
