//! Literal launch text inspection. No launch text is evaluated or executed.

mod lexer;
pub(super) use lexer::word_spans;
use lexer::{assignment_key, literal};

use serde::Serialize;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchError {
    Quoting,
    ShellSyntax,
    Placeholder,
    AssignmentOrder,
    DuplicateAssignment,
    InvalidEdit,
    InvalidTarget,
    Stale,
    RendererConflict,
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Quoting => "Resolve unfinished quotes or escapes before editing.",
            Self::ShellSyntax => {
                "Replace shell controls and expansions with literal launch options."
            }
            Self::Placeholder => "Use exactly one standalone lowercase %command% placeholder.",
            Self::AssignmentOrder => "Place NAME=value assignments before wrappers.",
            Self::DuplicateAssignment => "Resolve duplicate assignments before editing.",
            Self::InvalidEdit => "Use a unique literal assignment edit.",
            Self::InvalidTarget => {
                "Select an absolute Steam root, numeric account and nonzero app."
            }
            Self::Stale => "Reread the selected account and configuration revision before editing.",
            Self::RendererConflict => "Choose either DXVK or WineD3D, not both.",
        })
    }
}
impl std::error::Error for LaunchError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TokenKind {
    Assignment { key: String, value: String },
    Wrapper(String),
    Command,
    Argument(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaunchToken {
    pub span: Range<usize>,
    pub kind: TokenKind,
}

/// Original text and byte spans remain available even when editing is blocked.
#[derive(Debug)]
pub struct LaunchText<'a> {
    original: &'a str,
    tokens: Vec<LaunchToken>,
    issues: Vec<LaunchError>,
}

/// A selected assignment delta; None removes only that assignment's raw span.
#[derive(Debug)]
pub struct AssignmentEdit<'a> {
    pub key: &'a str,
    pub value: Option<&'a str>,
}

impl<'a> LaunchText<'a> {
    pub fn parse(original: &'a str) -> Self {
        let spans = word_spans(original);
        let command = spans
            .iter()
            .position(|span| &original[span.clone()] == "%command%");
        let mut parsed = Self {
            original,
            tokens: Vec::new(),
            issues: Vec::new(),
        };
        if original.matches("%command%").count() != 1
            || original.to_ascii_lowercase().matches("%command%").count() != 1
            || command.is_none()
        {
            parsed.issues.push(LaunchError::Placeholder);
        }
        // Newlines and controls in whitespace are shell syntax too.
        if original.chars().any(|ch| ch.is_control() && ch != '\t') {
            parsed.issues.push(LaunchError::ShellSyntax);
        }
        let mut wrappers = false;
        let mut keys = std::collections::HashSet::new();
        for (index, span) in spans.into_iter().enumerate() {
            let raw = &original[span.clone()];
            let decoded = match literal(raw) {
                Ok(decoded) => decoded,
                Err(issue) => {
                    parsed.issues.push(issue);
                    raw.to_owned()
                }
            };
            let kind = if Some(index) == command {
                TokenKind::Command
            } else if command.is_some_and(|command| index > command) {
                TokenKind::Argument(decoded)
            } else if let Some((key, _)) =
                raw.split_once('=').filter(|(key, _)| assignment_key(key))
            {
                if wrappers {
                    parsed.issues.push(LaunchError::AssignmentOrder);
                }
                if !keys.insert(key.to_owned()) {
                    parsed.issues.push(LaunchError::DuplicateAssignment);
                }
                TokenKind::Assignment {
                    key: key.to_owned(),
                    // The ASCII key and '=' are literal in both decoding paths.
                    value: decoded[key.len() + 1..].to_owned(),
                }
            } else {
                // Only raw, unquoted reserved words are controls. Quoting or
                // escaping any part makes a literal wrapper, not shell grammar.
                if matches!(
                    raw,
                    "!" | "if"
                        | "then"
                        | "else"
                        | "elif"
                        | "fi"
                        | "case"
                        | "esac"
                        | "for"
                        | "in"
                        | "do"
                        | "done"
                        | "while"
                        | "until"
                        | "select"
                        | "function"
                        | "time"
                        | "coproc"
                        | "{"
                        | "}"
                        | "[["
                        | "]]"
                ) {
                    parsed.issues.push(LaunchError::ShellSyntax);
                }
                wrappers = true;
                TokenKind::Wrapper(decoded)
            };
            parsed.tokens.push(LaunchToken { span, kind });
        }
        parsed
    }

    pub const fn original(&self) -> &'a str {
        self.original
    }
    pub fn tokens(&self) -> &[LaunchToken] {
        &self.tokens
    }
    pub fn issues(&self) -> &[LaunchError] {
        &self.issues
    }

    /// Recognition is independent of applicability and never includes suffix arguments.
    pub fn recognized(&self, token: &LaunchToken) -> Option<super::LaunchParam> {
        let (name, value) = match &token.kind {
            TokenKind::Assignment { key, value } => (key, Some(value)),
            TokenKind::Wrapper(name) => (name, None),
            TokenKind::Command | TokenKind::Argument(_) => return None,
        };
        super::PARAMETER_WHITELIST
            .iter()
            .find(|param| param.name == *name && param.value.is_some() == value.is_some())
            .map(|param| super::LaunchParam {
                value: value.cloned(),
                ..param.clone()
            })
    }

    /// Only the revision-bound snapshot exposes rewriting publicly.
    pub(crate) fn rewrite(&self, edits: &[AssignmentEdit<'_>]) -> Result<String, LaunchError> {
        if edits.is_empty() {
            return Ok(self.original.to_owned());
        }
        if let Some(issue) = self.issues.first() {
            return Err(*issue);
        }
        let mut output = self.original.to_owned();
        let mut replacements = Vec::new();
        let mut keys = std::collections::HashSet::new();
        for edit in edits {
            if !assignment_key(edit.key) || !keys.insert(edit.key) {
                return Err(LaunchError::InvalidEdit);
            }
            let replacement = match edit.value {
                Some(value) if value.chars().any(char::is_control) => {
                    return Err(LaunchError::InvalidEdit);
                }
                Some(value) => format!("{}='{}'", edit.key, value.replace('\'', "'\\''")),
                None => String::new(),
            };
            let span = self.tokens.iter().find_map(|token| match &token.kind {
                TokenKind::Assignment { key, .. } if key == edit.key => Some(token.span.clone()),
                TokenKind::Assignment { .. }
                | TokenKind::Wrapper(_)
                | TokenKind::Command
                | TokenKind::Argument(_) => None,
            });
            match span {
                Some(span) => replacements.push((span, replacement)),
                None if edit.value.is_some() => {
                    replacements.push((0..0, format!("{replacement} ")))
                }
                None => {}
            }
        }
        replacements.sort_by_key(|(span, _)| (span.start, span.end));
        for (span, replacement) in replacements.into_iter().rev() {
            output.replace_range(span, &replacement);
        }
        if let Some(issue) = LaunchText::parse(&output).issues.first() {
            return Err(*issue);
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests;
