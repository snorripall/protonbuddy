use super::LaunchError;
use std::ops::Range;

pub(in crate::params) fn word_spans(input: &str) -> Vec<Range<usize>> {
    let (mut spans, mut start, mut quote, mut escaped) = (Vec::new(), None, None, false);
    for (index, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        // Shell blanks delimit words; Unicode whitespace is literal word data.
        // Newlines delimit inspection tokens but separately block all edits.
        if quote.is_none() && matches!(ch, ' ' | '\t' | '\n') {
            if let Some(start) = start.take() {
                spans.push(start..index);
            }
            continue;
        }
        start.get_or_insert(index);
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None | Some('"'), '\\') => escaped = true,
            _ => {}
        }
    }
    if let Some(start) = start {
        spans.push(start..input.len());
    }
    spans
}

pub(super) fn literal(raw: &str) -> Result<String, LaunchError> {
    let (mut result, mut quote, mut chars) = (String::new(), None, raw.chars());
    while let Some(ch) = chars.next() {
        if ch.is_control() {
            return Err(LaunchError::ShellSyntax);
        }
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None | Some('"'), '\\') => {
                let next = chars.next().ok_or(LaunchError::Quoting)?;
                if next.is_control() {
                    return Err(LaunchError::ShellSyntax);
                }
                if quote == Some('"') && !matches!(next, '$' | '`' | '"' | '\\') {
                    result.push('\\');
                }
                result.push(next);
            }
            (None | Some('"'), '$' | '`')
            | (
                None,
                ';' | '&' | '|' | '<' | '>' | '(' | ')' | '{' | '}' | '#' | '*' | '?' | '[' | ']'
                | '~',
            ) => return Err(LaunchError::ShellSyntax),
            _ => result.push(ch),
        }
    }
    match quote {
        None => Ok(result),
        Some(_) => Err(LaunchError::Quoting),
    }
}

pub(super) fn assignment_key(key: &str) -> bool {
    !key.is_empty()
        && key.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphabetic() || byte == b'_' || (index != 0 && byte.is_ascii_digit())
        })
}
