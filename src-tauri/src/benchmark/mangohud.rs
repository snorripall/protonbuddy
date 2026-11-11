//! Schema verified against MangoHUD 0.8.2, logging.cpp at
//! a37b007e8018738270c9282c3a53b0ed7e786bcf. The logger emits unquoted numeric
//! metrics, frametime in milliseconds, elapsed in nanoseconds, and separate summaries.
use super::{
    Columns, Header, ImportError, MAX_INPUT_BYTES, MAX_LINE_BYTES, MAX_SAMPLES,
    NORMALIZATION_METHOD, NumericRow, PARSER_VERSION, types::*,
};
use sha2::{Digest, Sha256};

/// Normalize a completed external log. Sampling evidence must come from the caller;
/// neither FPS nor elapsed spacing proves that logging happened once per frame.
///
/// # Errors
/// Refuses unknown schemas, resource-limit violations, elapsed resets and input
/// without a valid time series. Malformed optional cells remain absent with diagnostics.
pub fn parse_mangohud(
    input: &[u8],
    source: CaptureSource,
) -> Result<MangoHudDocument, ImportError> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(ImportError::InputLimit);
    }
    let text = std::str::from_utf8(input).map_err(|_| ImportError::InvalidUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (index, line) in text.lines().enumerate() {
        if line.len() > MAX_LINE_BYTES {
            return Err(ImportError::LineLimit { line: index + 1 });
        }
    }
    let header = Header::find(text)?;
    let mut metadata = CaptureMetadata {
        schema_version: RecordVersion::V1,
        source,
        source_sha256: format!("{:x}", Sha256::digest(input)),
        format_version: "mangohud-csv-v1".to_owned(),
        parser_version: PARSER_VERSION.to_owned(),
        normalization_method: NORMALIZATION_METHOD.to_owned(),
        format_evidence: header.evidence.clone(),
        diagnostic_count: 0,
    };
    match header.columns {
        Columns::Samples {
            fps,
            frametime,
            elapsed,
        } => {
            let mut samples = Vec::new();
            let mut diagnostics = Vec::new();
            let mut previous = None;
            let mut valid = false;
            for (index, line) in text.lines().enumerate().skip(header.line) {
                if line.trim().is_empty() {
                    continue;
                }
                if samples.len() == MAX_SAMPLES {
                    return Err(ImportError::SampleLimit);
                }
                let mut row = NumericRow::new(line, index + 1, header.names.len());
                let elapsed_ns = row.number::<u64>(elapsed, "elapsed").map(ElapsedNs);
                if let Some(time) = elapsed_ns {
                    if previous.is_some_and(|previous| time <= previous) {
                        return Err(ImportError::ElapsedReset { line: index + 1 });
                    }
                    previous = Some(time);
                }
                let sample = BenchmarkSample {
                    source_line: index + 1,
                    elapsed_ns,
                    fps: row.finite(fps, "fps").map(Fps),
                    frametime_ms: row.finite(frametime, "frametime").map(FrameTimeMs),
                };
                valid |= sample.elapsed_ns.is_some()
                    && (sample.fps.is_some() || sample.frametime_ms.is_some());
                samples.push(sample);
                diagnostics.extend(row.diagnostics);
            }
            if !valid {
                return Err(ImportError::NoValidTimeSeries);
            }
            metadata.diagnostic_count = diagnostics.len();
            Ok(MangoHudDocument::Samples(BenchmarkCapture {
                metadata,
                samples,
                diagnostics,
            }))
        }
        Columns::Summary {
            fps,
            frametime,
            low,
        } => {
            let mut rows = text
                .lines()
                .enumerate()
                .skip(header.line)
                .filter(|(_, line)| !line.trim().is_empty());
            let (index, line) = rows.next().ok_or(ImportError::InvalidSummary)?;
            if rows.next().is_some() {
                return Err(ImportError::InvalidSummary);
            }
            let mut row = NumericRow::new(line, index + 1, header.names.len());
            let average_fps = row.finite(fps, "Average FPS").map(Fps);
            let average_frametime_ms = row.finite(frametime, "Average Frame Time").map(FrameTimeMs);
            let upstream_low_1pct_fps = row.finite(low, "1% Min FPS").map(Fps);
            metadata.diagnostic_count = row.diagnostics.len();
            Ok(MangoHudDocument::Summary(BenchmarkSummary {
                metadata,
                average_fps,
                average_frametime_ms,
                upstream_low_1pct_fps,
                diagnostics: row.diagnostics,
            }))
        }
    }
}
