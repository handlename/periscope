use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// How often a child is checked for its end: often at first, since most git
/// commands end at once, then less often.
const POLL_FIRST: Duration = Duration::from_millis(1);
const POLL_LAST: Duration = Duration::from_millis(50);
const KILL_GRACE: Duration = Duration::from_secs(5);

/// Process groups started by `run` that have not finished yet, so the app can
/// end them when it quits.
static RUNNING: Mutex<Vec<libc::pid_t>> = Mutex::new(Vec::new());

#[derive(Debug)]
pub struct Output {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("failed to start {program}: {source}")]
    Spawn {
        program: String,
        source: std::io::Error,
    },
    #[error("timed out after {0:?}")]
    Timeout(Duration),
    #[error("failed while waiting for the process: {0}")]
    Wait(std::io::Error),
}

/// Runs `cmd` in its own process group, feeding `stdin` and collecting stdout and
/// stderr on separate threads so large inputs or outputs cannot fill a pipe and stall.
/// On timeout the whole group gets SIGTERM, then SIGKILL after a grace period.
// ponytail: blocks one thread per run; the queue runs one job at a time. Go async for parallel jobs.
pub fn run(cmd: Command, stdin: Vec<u8>, timeout: Duration) -> Result<Output, ProcessError> {
    run_logged(cmd, stdin, timeout, None)
}

/// `run`, also writing each stdout line to `log` as it arrives, prefixed with the
/// milliseconds since the start and a tab.
pub fn run_logged(
    mut cmd: Command,
    stdin: Vec<u8>,
    timeout: Duration,
    log: Option<&Path>,
) -> Result<Output, ProcessError> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| ProcessError::Spawn { program, source })?;
    let pgid = child.id() as libc::pid_t;
    RUNNING.lock().unwrap().push(pgid);

    let mut pipe_in = child.stdin.take().expect("stdin is piped");
    let writer = thread::spawn(move || {
        // The child may exit without reading everything; a broken pipe is fine.
        let _ = pipe_in.write_all(&stdin);
    });
    let stdout = match log {
        Some(log) => read_logged(child.stdout.take().expect("stdout is piped"), log),
        None => read_all(child.stdout.take().expect("stdout is piped")),
    };
    let stderr = read_all(child.stderr.take().expect("stderr is piped"));

    let status = wait_with_timeout(&mut child, timeout);
    if status.is_err() {
        kill_group(&mut child);
    }
    RUNNING.lock().unwrap().retain(|p| *p != pgid);
    let _ = writer.join();
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok(Output {
        status: status?,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

fn read_all(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        buf
    })
}

/// A log that cannot be written does not fail the run; the output is still kept.
fn read_logged(pipe: impl Read + Send + 'static, log: &Path) -> JoinHandle<Vec<u8>> {
    let start = Instant::now();
    let mut file = log
        .parent()
        .map(fs::create_dir_all)
        .unwrap_or(Ok(()))
        .and_then(|_| fs::File::create(log))
        .ok();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut reader = BufReader::new(pipe);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line).unwrap_or(0) > 0 {
            if let Some(f) = file.as_mut() {
                let ms = start.elapsed().as_millis();
                let ok = write!(f, "{ms}\t").and_then(|_| f.write_all(&line));
                let ok = ok.and_then(|_| {
                    if line.ends_with(b"\n") {
                        Ok(())
                    } else {
                        f.write_all(b"\n")
                    }
                });
                if ok.is_err() {
                    file = None;
                }
            }
            buf.append(&mut line);
        }
        buf
    })
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Result<ExitStatus, ProcessError> {
    let deadline = Instant::now() + timeout;
    let mut interval = POLL_FIRST;
    loop {
        if let Some(status) = child.try_wait().map_err(ProcessError::Wait)? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            return Err(ProcessError::Timeout(timeout));
        }
        thread::sleep(interval.min(deadline.saturating_duration_since(Instant::now())));
        interval = (interval * 2).min(POLL_LAST);
    }
}

/// Sends SIGKILL to every process group `run` is still waiting on. Called when
/// the app quits, which does not wait for jobs to finish.
pub fn kill_running() {
    for pgid in RUNNING.lock().unwrap().drain(..) {
        unsafe { libc::killpg(pgid, libc::SIGKILL) };
    }
}

/// The child's pid is also its process group id, because of `process_group(0)`.
pub fn kill_group(child: &mut Child) {
    let pgid = child.id() as libc::pid_t;
    unsafe { libc::killpg(pgid, libc::SIGTERM) };
    let deadline = Instant::now() + KILL_GRACE;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    // Grandchildren may outlive the leader; SIGKILL the whole group either way.
    unsafe { libc::killpg(pgid, libc::SIGKILL) };
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[test]
    fn captures_output_and_status() {
        let out = run(
            sh("cat; echo err >&2; exit 3"),
            b"hello".to_vec(),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(out.stdout, "hello");
        assert_eq!(out.stderr, "err\n");
        assert_eq!(out.status.code(), Some(3));
    }

    #[test]
    fn timeout_kills_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("bg.pid");
        let script = format!("sleep 60 & echo $! > {}; sleep 60", pidfile.display());
        let started = Instant::now();
        let err = run(sh(&script), Vec::new(), Duration::from_millis(300)).unwrap_err();
        assert!(matches!(err, ProcessError::Timeout(_)));
        assert!(started.elapsed() < Duration::from_secs(10));

        let pid: libc::pid_t = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "background child {pid} survived");
    }

    #[test]
    fn large_output_does_not_deadlock() {
        let input = vec![b'x'; 1_000_000];
        let out = run(
            sh("head -c 1000000 /dev/zero; wc -c >&2"),
            input,
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(out.stdout.len(), 1_000_000);
        assert_eq!(out.stderr.trim(), "1000000");
        assert!(out.status.success());
    }

    #[test]
    fn missing_program_is_spawn_error() {
        let err = run(
            Command::new("/nonexistent/periscope-test"),
            Vec::new(),
            Duration::from_secs(1),
        )
        .unwrap_err();
        assert!(matches!(err, ProcessError::Spawn { .. }));
    }
}
