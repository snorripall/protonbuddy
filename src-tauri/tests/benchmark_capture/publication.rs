use super::{events::*, fixture::*, writer::Writer};
use rusqlite::Connection;
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::{
    mem::MaybeUninit,
    os::fd::OwnedFd,
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread::JoinHandle,
    time::Duration,
};

pub fn writer_break() {
    // Given: real store contention and a DB-open subscription BEFORE CLOSE.
    let f = Fixture::new("H14-publication-break");
    let target = f.target();
    let prepared = f.prepare();
    let output = prepared.retained().directory().to_owned();
    let (armed, events) = prepared.arm().unwrap();
    let active = armed.activate(&target).unwrap();
    configured(&events);
    let mut producer = Writer::start(&output.join("game.csv"), &f.input);
    producer.create();
    created(&events);
    println!(
        "H14_REGISTER sql-gate={} connection=private-transaction",
        f.database.display()
    );
    let gate = Connection::open(&f.database).unwrap();
    gate.execute_batch("BEGIN IMMEDIATE").unwrap();
    let opened = DatabaseOpen::subscribe(&f.database);

    // When: real store open is reached with SQL gated; request an actual break.
    producer.close();
    closed(&events);
    opened.wait();
    let completed = output.join("completed.csv");
    let before = std::fs::metadata(&completed).unwrap().len();
    let mut contender = Writer::conflicting(&completed, &f.input);
    let result = contender.try_write();
    let after = std::fs::metadata(&completed).unwrap().len();
    println!(
        "H14_SQL_BARRIER writer={result} before={before} after={after} publication_blocked=true"
    );
    gate.execute_batch("COMMIT").unwrap();
    drop(gate);
    println!("H14_SQL_GATE_CLOSED");
    drop(opened);

    // Then: no committed normalized rows; real break remains recoverable.
    finished(&events, CaptureState::Incomplete);
    let retained = active.finish().unwrap();
    assert_eq!(result, "BROKEN");
    assert_eq!(
        retained.outcome().error.as_ref().unwrap().issue,
        CaptureIssue::CompletionUnproven
    );
    for table in [
        "benchmark_captures",
        "benchmark_runs",
        "benchmark_samples",
        "benchmark_contexts",
    ] {
        assert_eq!(f.count(table), 0, "{table}");
    }
    f.receipt("H14-real-publication-break", &retained);
    contender.close();
    let recovered = discover(&f.root).unwrap().remove(0).finalize().unwrap();
    assert_eq!(recovered.state(), CaptureState::Imported);
    assert_eq!(f.count("benchmark_runs"), 1);
    f.receipt("H14-break-closed-explicit-recovery", &recovered);
}

struct DatabaseOpen {
    fd: Arc<OwnedFd>,
    watch: i32,
    event: Receiver<()>,
    worker: Option<JoinHandle<()>>,
}
impl DatabaseOpen {
    fn subscribe(path: &Path) -> Self {
        println!(
            "H14_REGISTER db-open={} resources=inotify,watch,reader,channel",
            path.display()
        );
        let fd = Arc::new(inotify::init(CreateFlags::CLOEXEC).unwrap());
        let watch = inotify::add_watch(&*fd, path, WatchFlags::OPEN).unwrap();
        let reader = fd.clone();
        let (send, event) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut bytes = [MaybeUninit::uninit(); 1024];
            let mut events = inotify::Reader::new(&*reader, &mut bytes);
            loop {
                let next = events.next().unwrap();
                if next.events().contains(ReadFlags::OPEN) {
                    if send.send(()).is_err() {
                        eprintln!("H14 DB-open receiver closed during unwind");
                    }
                    break;
                }
                if next.events().contains(ReadFlags::IGNORED) {
                    break;
                }
            }
        });
        Self {
            fd,
            watch,
            event,
            worker: Some(worker),
        }
    }
    fn wait(&self) {
        self.event.recv_timeout(Duration::from_secs(30)).unwrap();
        println!("H14_EVENT DB_OPEN exact=true SQL_gate_held=true");
    }
}
impl Drop for DatabaseOpen {
    fn drop(&mut self) {
        inotify::remove_watch(&*self.fd, self.watch).unwrap();
        self.worker.take().unwrap().join().unwrap();
        println!("H14_DB_OBSERVER_CLOSED watch=removed reader=joined fd=RAII");
    }
}
