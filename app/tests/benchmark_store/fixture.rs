pub use protonbuddy_lib::benchmark::{store::*, types::*};
use rusqlite::Connection;
use std::{fs, path::PathBuf};
use tempfile::TempDir;

pub const FRAME: &[u8] = include_bytes!("../fixtures/benchmark/per-frame.csv");
pub const SUMMARY: &[u8] = include_bytes!("../fixtures/benchmark/summary.csv");

pub struct Sandbox {
    pub path: PathBuf,
    directory: Option<TempDir>,
    label: &'static str,
}
impl Sandbox {
    pub fn new(label: &'static str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("data/protonbuddy/protonbuddy.db");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        Connection::open(&path)
            .unwrap()
            .execute_batch(include_str!("legacy.sql"))
            .unwrap();
        println!("FIXTURE_CREATED {label} {}", directory.path().display());
        Self {
            path,
            directory: Some(directory),
            label,
        }
    }
    pub fn open(&self) -> BenchmarkStore {
        BenchmarkStore::open(&self.path).unwrap()
    }
    pub fn sql(&self, sql: &str) {
        Connection::open(&self.path)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }
    pub fn count(&self, table: &str) -> i64 {
        Connection::open(&self.path)
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }
    pub fn state(&self) -> Vec<Vec<Vec<String>>> {
        let conn = Connection::open(&self.path).unwrap();
        [
            "benchmark_captures",
            "benchmark_runs",
            "benchmark_contexts",
            "benchmark_samples",
            "performances",
            "games_cache",
            "game_configurations",
        ]
        .into_iter()
        .map(|table| {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
                .unwrap();
            let columns = stmt.column_count();
            stmt.query_map([], |row| {
                Ok((0..columns)
                    .map(|i| format!("{:?}", row.get_ref(i).unwrap()))
                    .collect())
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        })
        .collect()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Some(directory) = self.directory.take() {
            let path = directory.path().to_owned();
            directory.close().unwrap();
            assert_eq!(
                fs::metadata(&path).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
            println!("FIXTURE_CLEANUP {} {} ENOENT", self.label, path.display());
        }
    }
}

pub fn game() -> GameKey {
    GameKey {
        installation_id: "installation-fixture".into(),
        app_id: "42".into(),
    }
}
pub fn context(id: &str) -> BenchmarkContext {
    BenchmarkContext {
        schema_version: RecordVersion::V1,
        context_id: ContextId(id.into()),
        declared: DeclaredSettings {
            resolution: Some(Resolution {
                width: 1920,
                height: 1080,
            }),
            recognized_launch_settings: vec![("DXVK_ASYNC".into(), "1".into())],
            ..Default::default()
        },
        observed: ObservedContext::default(),
    }
}
pub fn run(id: &str) -> BenchmarkRun {
    BenchmarkRun {
        schema_version: RecordVersion::V1,
        run_id: RunId(id.into()),
        capture_id: CaptureId(format!("capture-{id}")),
        context_id: ContextId(format!("context-{id}")),
        name: "benchmark".into(),
        scenario: "offline-scene".into(),
        protocol: Some("protocol-v1".into()),
        replicate_group: None,
        window: None,
        metric_method: None,
    }
}
pub fn import(
    store: &mut BenchmarkStore,
    run: &BenchmarkRun,
    context: &BenchmarkContext,
) -> Result<StoredRun, StoreError> {
    store.import(RunImport {
        bytes: FRAME,
        source: CaptureSource {
            capture_id: run.capture_id.clone(),
            sampling: SamplingProvenance::Declared(SamplingMode::PerFrame),
        },
        game: &game(),
        run,
        context,
    })
}
