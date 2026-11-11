use super::*;
use crate::params::launch_options::{LaunchText, TokenKind};

/// Use the accepted lossless lexer; only Wine's literal value grammar is narrower.
pub(super) fn launch(input: &str) -> Result<Launch> {
    let parsed = LaunchText::parse(input);
    if input.len() > MAX_LAUNCH_BYTES || !parsed.issues().is_empty() {
        return Err(needs(ConfigurationReason::LaunchGrammar));
    }
    let mut wine = None;
    for token in parsed.tokens() {
        let span = &token.span;
        let word = &input[span.clone()];
        match &token.kind {
            TokenKind::Command => break,
            TokenKind::Argument(_) => {}
            TokenKind::Wrapper(_) => {
                if !matches!(
                    word,
                    "gamemoderun" | "mangohud" | "prime-run" | "gameperformance"
                ) {
                    return Err(needs(ConfigurationReason::LaunchGrammar));
                }
            }
            TokenKind::Assignment { key: name, .. } => {
                if name.eq_ignore_ascii_case("WINEDLLOVERRIDES") {
                    if name != "WINEDLLOVERRIDES" || wine.is_some() {
                        return Err(needs(ConfigurationReason::WineGrammar));
                    }
                    let start = span.start + name.len() + 1;
                    let value = &input[start..span.end];
                    let quoted = value.starts_with(['"', '\'']);
                    let value_span = if quoted {
                        if value.len() < 2 || value.as_bytes().first() != value.as_bytes().last() {
                            return Err(needs(ConfigurationReason::WineGrammar));
                        }
                        start + 1..span.end - 1
                    } else {
                        start..span.end
                    };
                    if input[value_span.clone()].contains(['\\', '"', '\'']) {
                        return Err(needs(ConfigurationReason::WineGrammar));
                    }
                    wine = Some(Assignment {
                        word: span.clone(),
                        value: value_span,
                        quoted,
                    });
                }
            }
        }
    }
    Ok(Launch { wine })
}
