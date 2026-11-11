use super::*;

struct WineRule {
    name: String,
    span: Range<usize>,
    value: Range<usize>,
    order: WineLoadOrder,
}

fn wine_rules(input: &str, assignment: &Assignment) -> Result<Vec<WineRule>> {
    let value = &input[assignment.value.clone()];
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut names = HashSet::new();
    let mut cursor = assignment.value.start;
    let mut rules = Vec::new();
    for part in value.split(';') {
        let (name, value) = part
            .split_once('=')
            .ok_or_else(|| needs(ConfigurationReason::WineGrammar))?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            || !names.insert(name.to_ascii_lowercase())
        {
            return Err(needs(ConfigurationReason::WineGrammar));
        }
        rules.push(WineRule {
            name: name.to_ascii_lowercase(),
            span: cursor..cursor + part.len(),
            value: cursor + name.len() + 1..cursor + part.len(),
            order: order(value)?,
        });
        cursor += part.len() + 1;
    }
    Ok(rules)
}

/// Inspect only one loader; unsupported grammar has no mutation side effects.
pub fn owned_rule(input: &str, loader: &LoaderName) -> Result<Option<WineLoadOrder>> {
    if input.is_empty() {
        return Ok(None);
    }
    let parsed = launch(input)?;
    let name = String::from(loader.clone());
    match parsed.wine {
        None => Ok(None),
        Some(assignment) => Ok(wine_rules(input, &assignment)?
            .iter()
            .find(|rule| rule.name == name)
            .map(|rule| rule.order)),
    }
}

pub(super) fn merge(
    input: &str,
    presence: FieldPresence,
    loader: &LoaderName,
    after: WineLoadOrder,
) -> Result<(Vec<Edit>, RuleDelta)> {
    let name = String::from(loader.clone());
    let mut delta = RuleDelta {
        loader: loader.clone(),
        before: None,
        after,
        before_value: None,
        assignment_before: None,
        launch_before: presence,
        introduced_quotes: false,
    };
    if input.is_empty() {
        return Ok((
            vec![Edit {
                span: 0..0,
                replacement: format!(
                    "WINEDLLOVERRIDES=\"{name}={}\" %command%",
                    order_text(after)
                ),
            }],
            delta,
        ));
    }
    let parsed = launch(input)?;
    let Some(assignment) = parsed.wine else {
        return Ok((
            vec![Edit {
                span: 0..0,
                replacement: format!("WINEDLLOVERRIDES=\"{name}={}\" ", order_text(after)),
            }],
            delta,
        ));
    };
    let rules = wine_rules(input, &assignment)?;
    delta.assignment_before = Some(if rules.is_empty() {
        FieldPresence::Empty
    } else {
        FieldPresence::Present
    });
    if let Some(rule) = rules.iter().find(|rule| rule.name == name) {
        delta.before = Some(rule.order);
        delta.before_value = Some(input[rule.value.clone()].to_owned());
        return Ok((
            vec![Edit {
                span: rule.value.clone(),
                replacement: order_text(after).to_owned(),
            }],
            delta,
        ));
    }
    let addition = format!(
        "{}{name}={}",
        if rules.is_empty() { "" } else { ";" },
        order_text(after)
    );
    let edits = if assignment.quoted || rules.is_empty() {
        vec![Edit {
            span: assignment.value.end..assignment.value.end,
            replacement: addition,
        }]
    } else {
        delta.introduced_quotes = true;
        vec![
            Edit {
                span: assignment.value.start..assignment.value.start,
                replacement: "\"".to_owned(),
            },
            Edit {
                span: assignment.value.end..assignment.value.end,
                replacement: format!("{addition}\""),
            },
        ]
    };
    Ok((edits, delta))
}

pub(super) fn restore(input: &str, delta: &RuleDelta) -> Result<Vec<Edit>> {
    let parsed = launch(input)?;
    let assignment = parsed.wine.ok_or(UpscalingError::Conflict)?;
    let rules = wine_rules(input, &assignment)?;
    let name = String::from(delta.loader.clone());
    let index = rules
        .iter()
        .position(|rule| rule.name == name)
        .ok_or(UpscalingError::Conflict)?;
    let rule = &rules[index];
    if rule.order != delta.after
        || delta.before_value.as_deref().map(order).transpose()? != delta.before
    {
        return Err(UpscalingError::Conflict.into());
    }
    if let Some(before) = &delta.before_value {
        return Ok(vec![Edit {
            span: rule.value.clone(),
            replacement: before.clone(),
        }]);
    }
    if rules.len() == 1 && delta.assignment_before.is_none() {
        let end = if input.as_bytes().get(assignment.word.end) == Some(&b' ') {
            assignment.word.end + 1
        } else {
            assignment.word.end
        };
        let remove = Edit {
            span: assignment.word.start..end,
            replacement: String::new(),
        };
        if delta.launch_before != FieldPresence::Present && edited(input, &[remove]) == "%command%"
        {
            return Ok(vec![Edit {
                span: 0..input.len(),
                replacement: String::new(),
            }]);
        }
        return Ok(vec![Edit {
            span: assignment.word.start..end,
            replacement: String::new(),
        }]);
    }
    let span = if index != 0 {
        rule.span.start - 1..rule.span.end
    } else if rules.len() > 1 {
        rule.span.start..rule.span.end + 1
    } else {
        rule.span.clone()
    };
    let mut edits = vec![Edit {
        span,
        replacement: String::new(),
    }];
    if delta.introduced_quotes && assignment.quoted && rules.len() == 2 {
        // Only remove our introduced quoting when the remaining rule still
        // fits the original unquoted grammar.
        edits.insert(
            0,
            Edit {
                span: assignment.value.start - 1..assignment.value.start,
                replacement: String::new(),
            },
        );
        edits.push(Edit {
            span: assignment.value.end..assignment.value.end + 1,
            replacement: String::new(),
        });
    }
    Ok(edits)
}
