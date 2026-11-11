use super::*;
use crate::benchmark::{
    store::{BenchmarkStore, GameKey, RunImport, StoreError},
    types::*,
};
use rustix::fs::{RenameFlags, renameat_with};

pub(super) fn import(
    record: &mut RetainedCapture,
    explicit: bool,
    owner: &lease::CompletionThread,
) -> Result<()> {
    let directory = record.open()?;
    record.root()?.validate()?;
    record.target.current()?;
    if !explicit {
        record.delta.require_owned(&record.target.revision()?)?;
    }
    let identity = record.log.clone().ok_or_else(unproven)?;
    // Retire the producer's pathname first. A subsequent open of the original
    // pathname cannot change this inode. Existing writer handles still refuse.
    if identity.name != "completed.csv" {
        renameat_with(
            &directory.fd,
            identity.name.as_str(),
            &directory.fd,
            "completed.csv",
            RenameFlags::NOREPLACE,
        )
        .map_err(io)?;
        record.log = Some(manifest::LogIdentity {
            name: "completed.csv".into(),
            ..identity
        });
        record.persist()?;
    }
    let log = record.log.as_ref().ok_or_else(unproven)?;
    let completed = owner.read(&directory, log)?;
    let bytes = completed.bytes();
    let context = match &record.context {
        Some(context) => context.clone(),
        None if explicit => record.target.snapshot(
            &record.id,
            "Explicit finalization; creation unobserved; fresh Steam declarations, runtime unknown",
        )?,
        None => return Err(unproven()),
    };
    let game = GameKey {
        installation_id: context
            .observed
            .installation_id
            .clone()
            .ok_or_else(unproven)?,
        app_id: context.observed.game_id.clone().ok_or_else(unproven)?,
    };
    let run = BenchmarkRun {
        schema_version: RecordVersion::V1,
        run_id: RunId(record.id.clone()),
        capture_id: CaptureId(record.id.clone()),
        context_id: context.context_id.clone(),
        name: record.scenario.clone(),
        scenario: record.scenario.clone(),
        protocol: Some(record.protocol.clone()),
        replicate_group: None,
        window: None,
        metric_method: None,
    };
    let source = CaptureSource {
        capture_id: run.capture_id.clone(),
        // Owned configuration is a declaration, not measured runtime evidence.
        sampling: SamplingProvenance::Declared(SamplingMode::PerFrame),
    };
    let document = crate::benchmark::mangohud::parse_mangohud(bytes, source.clone())
        .map_err(|_| CaptureError::new(CaptureStage::Import, CaptureIssue::InvalidLog))?;
    if !matches!(document, MangoHudDocument::Samples(_)) {
        return Err(CaptureError::new(
            CaptureStage::Import,
            CaptureIssue::InvalidLog,
        ));
    }
    directory.validate()?;
    record.target.current()?;
    completed.validate(&directory, log)?;
    let mut store = BenchmarkStore::open(&record.database)
        .map_err(|_| CaptureError::new(CaptureStage::Import, CaptureIssue::Storage))?;
    let mut rejected = None;
    let saved = store
        .import_guarded(
            RunImport {
                bytes,
                source,
                game: &game,
                run: &run,
                context: &context,
            },
            || {
                let checked = (|| {
                    record.root()?.validate()?;
                    record.target.current()?;
                    if !explicit {
                        record.delta.require_owned(&record.target.revision()?)?;
                    }
                    completed.validate(&directory, log)
                })();
                checked.map_err(|error| {
                    rejected = Some(error);
                    StoreError::Io(std::io::ErrorKind::Interrupted)
                })
            },
        )
        .map_err(|_| {
            rejected
                .unwrap_or_else(|| CaptureError::new(CaptureStage::Import, CaptureIssue::Storage))
        })?;
    record.context = Some(saved.context);
    record.outcome.state = CaptureState::Imported;
    record.outcome.run_id = Some(saved.run.run_id);
    record.outcome.error = None;
    record.persist()
}

fn unproven() -> CaptureError {
    CaptureError::new(CaptureStage::Finalize, CaptureIssue::CompletionUnproven)
}
