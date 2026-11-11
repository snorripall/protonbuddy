use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::Duration,
};
pub struct Writer {
    child: Option<Child>,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    output: Option<JoinHandle<()>>,
    error: Option<JoinHandle<Vec<u8>>>,
}
impl Writer {
    pub fn start(path: &Path, source: &Path) -> Self {
        Self::start_script(path, source, "writer.py")
    }
    pub fn conflicting(path: &Path, source: &Path) -> Self {
        Self::start_script(path, source, "lease_break.py")
    }
    fn start_script(path: &Path, source: &Path, script: &str) -> Self {
        println!(
            "T14_REGISTER writer={} stdin,stdout,stderr,two-reader-threads",
            path.display()
        );
        let mut child = Command::new("/usr/bin/python3")
            .args(["-I", "-B"])
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/benchmark_capture")
                    .join(script),
            )
            .arg(path)
            .arg(source)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let (tx, lines) = mpsc::channel();
        let output = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let error = thread::spawn(move || {
            let mut bytes = Vec::new();
            stderr.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let writer = Self {
            child: Some(child),
            input: Some(input),
            lines,
            output: Some(output),
            error: Some(error),
        };
        writer.expect("ARMED");
        writer
    }
    pub fn expect(&self, line: &str) {
        assert_eq!(
            self.lines.recv_timeout(Duration::from_secs(30)).unwrap(),
            line
        );
    }
    pub fn create(&mut self) {
        self.input.as_mut().unwrap().write_all(b"CREATE\n").unwrap();
        self.expect("OPEN");
    }
    pub fn try_write(&mut self) -> String {
        self.input.as_mut().unwrap().write_all(b"CREATE\n").unwrap();
        self.lines.recv_timeout(Duration::from_secs(30)).unwrap()
    }
    pub fn close(mut self) {
        self.input.as_mut().unwrap().write_all(b"CLOSE\n").unwrap();
        self.expect("CLOSED");
        self.reap();
    }
    fn reap(&mut self) {
        self.input.take();
        if let Some(mut child) = self.child.take() {
            let pid = child.id();
            let status = child.wait().unwrap();
            self.output.take().unwrap().join().unwrap();
            let error = self.error.take().unwrap().join().unwrap();
            assert!(
                status.success(),
                "{status} {:?}",
                String::from_utf8_lossy(&error)
            );
            assert!(error.is_empty());
            assert!(!Path::new(&format!("/proc/{pid}")).exists());
            println!("T14_WRITER_CLOSED pid={pid} exit=0 pipes=bothEOF threads=joined proc=ENOENT");
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.reap();
    }
}
