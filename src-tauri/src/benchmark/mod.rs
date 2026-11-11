//! Local benchmark normalization, independent of legacy scalar performance history.
pub mod capture;
pub mod compare;
pub mod context;
pub mod mangohud;
pub mod store;
pub mod types;

use std::fmt;

pub const MAX_INPUT_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_SAMPLES: usize = 2_000_000;
pub const MAX_LINE_BYTES: usize = 64 * 1024;
pub const PARSER_VERSION: &str = "pb-mangohud-v1";
pub const NORMALIZATION_METHOD: &str = "pb-normalized-samples-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    InputLimit,
    LineLimit { line: usize },
    SampleLimit,
    InvalidUtf8,
    UnknownFormat,
    DuplicateHeader { line: usize },
    ElapsedReset { line: usize },
    NoValidTimeSeries,
    InvalidSummary,
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "MangoHUD import refused: {self:?}")
    }
}

impl std::error::Error for ImportError {}

pub(super) enum Columns {
    Samples {
        fps: usize,
        frametime: usize,
        elapsed: usize,
    },
    Summary {
        fps: usize,
        frametime: usize,
        low: usize,
    },
}

pub(super) struct Header<'a> {
    pub columns: Columns,
    pub names: Vec<&'a str>,
    pub line: usize,
    pub evidence: types::FormatEvidence,
}

impl<'a> Header<'a> {
    pub fn find(text: &'a str) -> Result<Self, ImportError> {
        let mut evidence = types::FormatEvidence::SchemaOnly;
        let mut rows = text.lines().enumerate();
        while let Some((index, line)) = rows.next() {
            let line = line.trim();
            match line {
                ""
                | "---------------------SYSTEM INFO---------------------"
                | "--------------------FRAME METRICS--------------------" => continue,
                "v1" => {
                    let (_, version) = rows.next().ok_or(ImportError::UnknownFormat)?;
                    evidence = match version.trim().trim_start_matches('v') {
                        "0.8.2" => types::FormatEvidence::PinnedVersion,
                        _ => types::FormatEvidence::UnverifiedVersion(version.trim().to_owned()),
                    };
                    continue;
                }
                "os,cpu,gpu,ram,kernel,driver,cpuscheduler" => {
                    rows.next().ok_or(ImportError::UnknownFormat)?;
                    continue;
                }
                _ => {}
            }
            let names: Vec<_> = line.split(',').map(str::trim).collect();
            let position = |name| names.iter().position(|column| *column == name);
            let columns = match (position("fps"), position("frametime"), position("elapsed")) {
                (Some(fps), Some(frametime), Some(elapsed)) => Columns::Samples {
                    fps,
                    frametime,
                    elapsed,
                },
                _ => match (
                    position("Average FPS"),
                    position("Average Frame Time"),
                    position("1% Min FPS"),
                ) {
                    (Some(fps), Some(frametime), Some(low)) => Columns::Summary {
                        fps,
                        frametime,
                        low,
                    },
                    _ => return Err(ImportError::UnknownFormat),
                },
            };
            let mut unique = std::collections::HashSet::new();
            if names.iter().any(|name| !unique.insert(*name)) {
                return Err(ImportError::DuplicateHeader { line: index + 1 });
            }
            return Ok(Self {
                columns,
                names,
                line: index + 1,
                evidence,
            });
        }
        Err(ImportError::UnknownFormat)
    }
}

pub(super) struct NumericRow<'a> {
    pub fields: Vec<&'a str>,
    pub line: usize,
    pub diagnostics: Vec<types::RowDiagnostic>,
}

impl<'a> NumericRow<'a> {
    pub fn new(text: &'a str, line: usize, width: usize) -> Self {
        let fields: Vec<_> = text.split(',').map(str::trim).collect();
        let mut row = Self {
            fields,
            line,
            diagnostics: Vec::new(),
        };
        if row.fields.len() != width {
            row.diagnose("row", types::DiagnosticKind::RowWidth);
        }
        row
    }

    pub fn diagnose(&mut self, column: &str, kind: types::DiagnosticKind) {
        self.diagnostics.push(types::RowDiagnostic {
            source_line: self.line,
            column: column.to_owned(),
            kind,
        });
    }

    pub fn number<T: std::str::FromStr>(&mut self, index: usize, name: &str) -> Option<T> {
        match self.fields.get(index).copied() {
            None | Some("") => {
                self.diagnose(name, types::DiagnosticKind::MissingValue);
                None
            }
            Some(text) => match text.parse() {
                Ok(number) => Some(number),
                Err(_) => {
                    self.diagnose(name, types::DiagnosticKind::InvalidNumeric);
                    None
                }
            },
        }
    }

    pub fn finite(&mut self, index: usize, name: &str) -> Option<f64> {
        let number: f64 = self.number(index, name)?;
        if number.is_finite() && number >= 0.0 {
            Some(number)
        } else {
            self.diagnose(name, types::DiagnosticKind::InvalidNumeric);
            None
        }
    }
}
