use super::*;
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::{
    fs::{self, File},
    mem::MaybeUninit,
    os::{fd::OwnedFd, unix::fs::MetadataExt},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::JoinHandle,
};

pub(super) struct Observer {
    fd: Arc<OwnedFd>,
    watch: i32,
    pub sender: Sender<CaptureEvent>,
    pub gate: Arc<Mutex<Option<CaptureState>>>,
    pub lease: File,
}
impl Observer {
    pub fn arm(record: &RetainedCapture) -> Result<(Self, Receiver<CaptureEvent>)> {
        let lease = record.root()?.lock()?;
        let directory = record.open()?;
        let fd = Arc::new(inotify::init(CreateFlags::CLOEXEC).map_err(io)?);
        let watch = inotify::add_watch(
            &*fd,
            directory.path.as_path(),
            WatchFlags::CREATE
                | WatchFlags::CLOSE_WRITE
                | WatchFlags::MOVED_FROM
                | WatchFlags::MOVED_TO
                | WatchFlags::DELETE
                | WatchFlags::DELETE_SELF
                | WatchFlags::MOVE_SELF
                | WatchFlags::ONLYDIR
                | WatchFlags::DONT_FOLLOW,
        )
        .map_err(io)?;
        directory.validate()?;
        let (sender, receiver) = mpsc::channel();
        Ok((
            Self {
                fd,
                watch,
                sender,
                gate: Arc::new(Mutex::new(None)),
                lease,
            },
            receiver,
        ))
    }
    pub fn spawn(self, record: RetainedCapture) -> Result<super::lifecycle::ActiveCapture> {
        let fd = self.fd.clone();
        let gate = self.gate.clone();
        let sender = self.sender.clone();
        let watch = self.watch;
        let worker: JoinHandle<Result<RetainedCapture>> = std::thread::Builder::new()
            .name("pb-capture".into())
            .spawn(move || {
                let _lease = self.lease;
                let mut record = record;
                let result = observe(&fd, &gate, &sender, &mut record);
                if let Err(error) = result {
                    record.incomplete(error);
                }
                if record.state() != CaptureState::Imported
                    && let Some(CaptureState::Cancelled) = *gate.lock().map_err(io)?
                {
                    record.outcome.state = CaptureState::Cancelled;
                    record.outcome.error = None;
                }
                record.restore();
                let persisted = record.persist();
                match inotify::remove_watch(&*fd, watch) {
                    Ok(()) | Err(rustix::io::Errno::INVAL) => {}
                    Err(error) => return Err(io(error)),
                }
                persisted?;
                send(&sender, CaptureEvent::Finished(record.outcome.clone()));
                Ok(record)
            })
            .map_err(io)?;
        Ok(super::lifecycle::ActiveCapture {
            fd: Some(self.fd),
            watch: self.watch,
            gate: self.gate,
            worker: Some(worker),
        })
    }
}
fn observe(
    fd: &OwnedFd,
    gate: &Mutex<Option<CaptureState>>,
    sender: &Sender<CaptureEvent>,
    record: &mut RetainedCapture,
) -> Result<()> {
    let owner = lease::CompletionThread::enter()?;
    send(sender, CaptureEvent::Configured);
    let mut bytes = [MaybeUninit::uninit(); 8192];
    let mut reader = inotify::Reader::new(fd, &mut bytes);
    loop {
        let event = match reader.next() {
            Ok(event) => event,
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(io(error)),
        };
        if gate.lock().map_err(io)?.is_some() {
            return Err(lost());
        }
        let flags = event.events();
        if flags.intersects(
            ReadFlags::QUEUE_OVERFLOW
                | ReadFlags::IGNORED
                | ReadFlags::DELETE_SELF
                | ReadFlags::MOVE_SELF
                | ReadFlags::UNMOUNT,
        ) {
            return Err(lost());
        }
        let Some(name) = event.file_name().and_then(|n| n.to_str().ok()) else {
            continue;
        };
        if !sample_name(name) {
            continue;
        }
        record.root()?.validate()?;
        let directory = record.open()?;
        if flags.contains(ReadFlags::CREATE) {
            if record.log.is_some() {
                return Err(lost());
            }
            record.delta.require_owned(&record.target.revision()?)?;
            let meta = fs::symlink_metadata(directory.path.join(name)).map_err(io)?;
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(files::unsafe_path());
            }
            let context = record.target.snapshot(&record.id,
                "inotify CREATE receipt; fresh selected-account Steam manifest/declarations; runtime unknown")?;
            record.log = Some(manifest::LogIdentity {
                name: name.into(),
                device: meta.dev(),
                inode: meta.ino(),
            });
            record.context = Some(context.clone());
            record.outcome.state = CaptureState::Recording;
            record.persist()?;
            send(
                sender,
                CaptureEvent::Created {
                    filename: name.into(),
                    context: Box::new(context),
                },
            );
        }
        if flags.intersects(ReadFlags::MOVED_FROM | ReadFlags::MOVED_TO | ReadFlags::DELETE) {
            return Err(lost());
        }
        if flags.contains(ReadFlags::CLOSE_WRITE) {
            if record.log.as_ref().is_none_or(|log| log.name != name) {
                return Err(lost());
            }
            send(
                sender,
                CaptureEvent::ClosedWrite {
                    filename: name.into(),
                },
            );
            let cancelled = gate.lock().map_err(io)?;
            if cancelled.is_some() {
                return Err(lost());
            }
            return complete::import(record, false, &owner);
        }
    }
}
pub(super) fn sample_name(name: &str) -> bool {
    name.ends_with(".csv") && !name.ends_with("_summary.csv") && !name.starts_with('.')
}
fn lost() -> CaptureError {
    CaptureError::new(CaptureStage::Observe, CaptureIssue::ObserverLost)
}
fn send(sender: &Sender<CaptureEvent>, event: CaptureEvent) {
    if sender.send(event).is_err() {
        tracing::debug!("Capture event subscriber closed");
    }
}
