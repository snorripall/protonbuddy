use super::*;
use std::ops::Range;

pub(in crate::ui::game_edit_view) fn insert(
    text: &str,
    category: OverrideKind,
    raw: &str,
) -> String {
    let parsed = LaunchText::parse(text);
    let at = match category {
        OverrideKind::Env => parsed
            .tokens()
            .iter()
            .find(|token| matches!(token.kind, TokenKind::Wrapper(_) | TokenKind::Command))
            .map(|token| token.span.start)
            .unwrap_or(text.len()),
        OverrideKind::Wrapper => parsed
            .tokens()
            .iter()
            .find(|token| matches!(token.kind, TokenKind::Command))
            .map(|token| token.span.start)
            .unwrap_or(text.len()),
        OverrideKind::Argument => text.len(),
    };
    let mut result = text.to_owned();
    let before = if at > 0 && !matches!(text.as_bytes()[at - 1], b' ' | b'\t') {
        " "
    } else {
        ""
    };
    let after = if at < text.len() { " " } else { "" };
    result.insert_str(at, &format!("{before}{raw}{after}"));
    result
}

/// Change only tokens changed in the structured model. Existing literal spelling,
/// whitespace, and relative order are not reconstructed to render the command.
pub(in crate::ui::game_edit_view) fn reconcile(
    original: &str,
    previous: &str,
    desired: &str,
) -> String {
    if previous == desired {
        return original.into();
    }
    let old = LaunchText::parse(previous);
    let new = LaunchText::parse(desired);
    let source = LaunchText::parse(original);
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut additions = Vec::new();
    for category in OverrideKind::ALL {
        let old_tokens: Vec<_> = old
            .tokens()
            .iter()
            .filter(|token| kind(&token.kind) == Some(category))
            .collect();
        let new_tokens: Vec<_> = new
            .tokens()
            .iter()
            .filter(|token| kind(&token.kind) == Some(category))
            .collect();
        let source_tokens: Vec<_> = source
            .tokens()
            .iter()
            .filter(|token| kind(&token.kind) == Some(category))
            .collect();
        let mut used = vec![false; new_tokens.len()];
        let mut source_used = vec![false; source_tokens.len()];
        for token in old_tokens {
            let raw = &previous[token.span.clone()];
            let matching = new_tokens
                .iter()
                .enumerate()
                .find(|(i, token)| !used[*i] && &desired[token.span.clone()] == raw)
                .map(|(i, _)| i);
            let source_index = source_tokens
                .iter()
                .enumerate()
                .find(|(i, token)| !source_used[*i] && &original[token.span.clone()] == raw)
                .map(|(i, _)| i);
            if let Some(index) = source_index {
                source_used[index] = true;
            }
            match matching {
                Some(index) => used[index] = true,
                None => {
                    let managed = match category {
                        OverrideKind::Env => super::super::PRESET_ENV_VARS.contains(&raw),
                        OverrideKind::Wrapper => super::super::PRESET_WRAPPERS.contains(&raw),
                        OverrideKind::Argument => false,
                    };
                    let remove_all = managed
                        && !new_tokens
                            .iter()
                            .any(|token| &desired[token.span.clone()] == raw);
                    for (index, token) in source_tokens.iter().enumerate() {
                        if Some(index) == source_index
                            || (remove_all
                                && !source_used[index]
                                && &original[token.span.clone()] == raw)
                        {
                            source_used[index] = true;
                            edits.push((token.span.clone(), String::new()));
                        }
                    }
                }
            }
        }
        for (index, token) in new_tokens.iter().enumerate() {
            if !used[index] {
                additions.push((category, &desired[token.span.clone()]));
            }
        }
    }
    let mut result = original.to_owned();
    edits.sort_by_key(|(span, _)| span.start);
    for (span, replacement) in edits.into_iter().rev() {
        result.replace_range(span, &replacement);
    }
    for (category, raw) in additions {
        result = insert(&result, category, raw);
    }
    result
}

/// Category and underlying row index determine the span, never display position
/// or value equality. Zero-width rows represent entries owned by booster controls.
pub(in crate::ui::game_edit_view) fn replace_row(
    text: &str,
    id: RowId,
    row_words: &[usize],
    replacement: &str,
) -> Option<String> {
    let parsed = LaunchText::parse(text);
    let category_tokens: Vec<_> = parsed
        .tokens()
        .iter()
        .filter(|token| kind(&token.kind) == Some(id.kind))
        .collect();
    let mut owned = category_tokens.len().saturating_sub(row_words.iter().sum());
    let tokens: Vec<_> = category_tokens
        .into_iter()
        .filter(|token| {
            let raw = &text[token.span.clone()];
            let preset = match id.kind {
                OverrideKind::Env => super::super::PRESET_ENV_VARS.contains(&raw),
                OverrideKind::Wrapper => super::super::PRESET_WRAPPERS.contains(&raw),
                OverrideKind::Argument => false,
            };
            if preset && owned > 0 {
                owned -= 1;
                false
            } else {
                true
            }
        })
        .collect();
    let start: usize = row_words.iter().take(id.index).sum();
    let count = row_words.get(id.index).copied()?;
    if count == 0 {
        return None;
    }
    let first = tokens.get(start)?;
    let last = tokens.get(start + count - 1)?;
    let mut result = text.to_owned();
    result.replace_range(first.span.start..last.span.end, replacement);
    Some(result)
}
