use super::*;

enum VdfValue {
    Text(Token),
    Block { nodes: Vec<Node>, close: usize },
}
struct Node {
    key: Token,
    value: VdfValue,
}
struct VdfParser<'a> {
    input: &'a [u8],
    cursor: usize,
}
impl VdfParser<'_> {
    fn whitespace(&mut self) -> Result<()> {
        loop {
            while self
                .input
                .get(self.cursor)
                .is_some_and(u8::is_ascii_whitespace)
            {
                self.cursor += 1;
            }
            if self.input.get(self.cursor..self.cursor + 2) == Some(b"//") {
                while self
                    .input
                    .get(self.cursor)
                    .is_some_and(|byte| *byte != b'\n')
                {
                    self.cursor += 1;
                }
            } else if self.input.get(self.cursor..self.cursor + 2) == Some(b"/*") {
                self.cursor += 2;
                while self.input.get(self.cursor..self.cursor + 2) != Some(b"*/") {
                    if self.cursor >= self.input.len() {
                        return Err(needs(ConfigurationReason::VdfSyntax));
                    }
                    self.cursor += 1;
                }
                self.cursor += 2;
            } else {
                return Ok(());
            }
        }
    }
    fn token(&mut self) -> Result<Token> {
        self.whitespace()?;
        let start = self.cursor;
        let mut decoded = Vec::new();
        let mut offsets = Vec::new();
        let quoted = self.input.get(self.cursor) == Some(&b'"');
        if quoted {
            self.cursor += 1;
        }
        loop {
            let byte = self.input.get(self.cursor).copied();
            if quoted && byte == Some(b'"') {
                offsets.push(self.cursor);
                self.cursor += 1;
                break;
            }
            if !quoted
                && byte.is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'{' | b'}'))
            {
                offsets.push(self.cursor);
                break;
            }
            let byte = byte.ok_or_else(|| needs(ConfigurationReason::VdfSyntax))?;
            if byte == 0 || (!quoted && matches!(byte, b'"' | b'\\')) {
                return Err(needs(ConfigurationReason::VdfSyntax));
            }
            offsets.push(self.cursor);
            self.cursor += 1;
            if quoted && byte == b'\\' {
                let escaped = match self.input.get(self.cursor) {
                    Some(b'\\') => b'\\',
                    Some(b'"') => b'"',
                    Some(b'n') => b'\n',
                    Some(b'r') => b'\r',
                    Some(b't') => b'\t',
                    _ => return Err(needs(ConfigurationReason::VdfSyntax)),
                };
                decoded.push(escaped);
                self.cursor += 1;
            } else {
                decoded.push(byte);
            }
        }
        if self.cursor == start {
            return Err(needs(ConfigurationReason::VdfSyntax));
        }
        Ok(Token {
            span: start..self.cursor,
            text: String::from_utf8(decoded).map_err(|_| needs(ConfigurationReason::VdfSyntax))?,
            offsets,
        })
    }
    fn nodes(&mut self, depth: usize) -> Result<Vec<Node>> {
        if depth > 64 {
            return Err(needs(ConfigurationReason::VdfSyntax));
        }
        let mut nodes = Vec::new();
        let mut keys = HashSet::new();
        loop {
            self.whitespace()?;
            match self.input.get(self.cursor) {
                None if depth == 0 => return Ok(nodes),
                Some(b'}') if depth != 0 => return Ok(nodes),
                None | Some(b'}') => return Err(needs(ConfigurationReason::VdfSyntax)),
                Some(_) => {}
            }
            let key = self.token()?;
            if !keys.insert(key.text.to_ascii_lowercase()) {
                return Err(needs(ConfigurationReason::DuplicateKey));
            }
            self.whitespace()?;
            let value = if self.input.get(self.cursor) == Some(&b'{') {
                self.cursor += 1;
                let nodes = self.nodes(depth + 1)?;
                let close = self.cursor;
                self.cursor += 1;
                VdfValue::Block { nodes, close }
            } else {
                VdfValue::Text(self.token()?)
            };
            nodes.push(Node { key, value });
        }
    }
}

pub(super) fn launch_field(bytes: &[u8], app_id: u32) -> Result<LaunchField> {
    if bytes.len() > MAX_CONFIG_BYTES {
        return Err(needs(ConfigurationReason::VdfSyntax));
    }
    let mut nodes = VdfParser {
        input: bytes,
        cursor: 0,
    }
    .nodes(0)?;
    let app = app_id.to_string();
    let path = [
        "UserLocalConfigStore",
        "Software",
        "Valve",
        "Steam",
        "apps",
        &app,
    ];
    let mut app_close = 0;
    for key in path {
        let index = nodes
            .iter()
            .position(|node| node.key.text.eq_ignore_ascii_case(key))
            .ok_or_else(|| needs(ConfigurationReason::MissingApp))?;
        let node = nodes.swap_remove(index);
        match node.value {
            VdfValue::Block {
                nodes: child,
                close,
            } => {
                nodes = child;
                app_close = close;
            }
            VdfValue::Text(_) => return Err(needs(ConfigurationReason::VdfSyntax)),
        }
    }
    match nodes
        .into_iter()
        .find(|node| node.key.text.eq_ignore_ascii_case("LaunchOptions"))
    {
        None => Ok(LaunchField {
            token: None,
            key_start: app_close,
            app_close,
        }),
        Some(Node {
            key,
            value: VdfValue::Text(token),
        }) => {
            if bytes.get(token.span.start) != Some(&b'"') {
                return Err(needs(ConfigurationReason::VdfSyntax));
            }
            Ok(LaunchField {
                token: Some(token),
                key_start: key.span.start,
                app_close,
            })
        }
        Some(Node {
            value: VdfValue::Block { .. },
            ..
        }) => Err(needs(ConfigurationReason::VdfSyntax)),
    }
}

fn vdf_escape(text: &str) -> String {
    let mut encoded = String::new();
    for character in text.chars() {
        match character {
            '\\' => encoded.push_str("\\\\"),
            '"' => encoded.push_str("\\\""),
            '\n' => encoded.push_str("\\n"),
            '\r' => encoded.push_str("\\r"),
            '\t' => encoded.push_str("\\t"),
            character => encoded.push(character),
        }
    }
    encoded
}

pub(super) fn edit_field(bytes: &[u8], field: &LaunchField, edits: &[Edit]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(bytes).map_err(|_| needs(ConfigurationReason::VdfSyntax))?;
    let file_edits = match &field.token {
        Some(token) => edits
            .iter()
            .map(|edit| Edit {
                span: token.offsets[edit.span.start]..token.offsets[edit.span.end],
                replacement: vdf_escape(&edit.replacement),
            })
            .collect(),
        None => vec![Edit {
            span: field.app_close..field.app_close,
            replacement: format!("\"LaunchOptions\" \"{}\" ", vdf_escape(&edited("", edits))),
        }],
    };
    Ok(edited(text, &file_edits).into_bytes())
}
