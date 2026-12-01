use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a process asked to stop may take to exit before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(2);
/// How often the grace period looks whether the process has exited (std
/// has no wait with a timeout).
const EXIT_CHECK_INTERVAL: Duration = Duration::from_millis(50);

/// Stops `child` politely, then by force: `SIGTERM` (Claude Code and git
/// end their requests and exit), up to `STOP_GRACE` for it to exit, then
/// `SIGKILL`; reaped either way. Safe from pid reuse: the child is not
/// reaped before the signals, so its pid is still its own.
pub(crate) fn stop_child(child: &mut Child) {
    // Ask it to stop.
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    // Give it the grace period to exit.
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(EXIT_CHECK_INTERVAL),
            Err(_) => break,
        }
    }

    // Then end it.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::process::ExitStatusExt as _;
    use std::sync::mpsc;

    use super::*;

    /// The signal number of `SIGTERM`, the polite stop.
    const SIGTERM: i32 = 15;
    /// The signal number of `SIGKILL`, the forced stop.
    const SIGKILL: i32 = 9;
    /// What the stubborn child prints once it ignores `SIGTERM`.
    const READY_LINE: &str = "ready";
    /// How long the stubborn child may take to start and print its ready
    /// line: generous, since a whole workspace test run can slow a shell's
    /// start a lot.
    const READY_TIMEOUT: Duration = Duration::from_secs(30);
    /// How far past the grace period the forced stop may end: `SIGKILL` and
    /// the reap are immediate, so this only absorbs a loaded machine's
    /// scheduling delays.
    const KILL_SLACK: Duration = Duration::from_secs(10);

    /// A process that exits on `SIGTERM` stops at once; one that ignores it
    /// is killed once the grace period is over, and is gone afterwards.
    #[test]
    fn stops_politely_then_by_force() {
        // A plain process ends on the polite signal, before the grace period.
        let mut polite = Command::new("sleep").arg("30").spawn().expect("sleep");
        let started = Instant::now();
        stop_child(&mut polite);
        assert!(started.elapsed() < STOP_GRACE);
        let status = polite.try_wait().expect("reaped").expect("exited");
        assert_eq!(status.signal(), Some(SIGTERM));

        // A process that ignores `SIGTERM`: `exec` keeps the ignored signal,
        // so the process stopped is the `sleep` itself, not a shell that
        // would leave it behind.
        let mut stubborn = Command::new("sh")
            .args(["-c", "trap '' TERM; echo ready; exec sleep 30"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("sh");
        wait_for_ready_line(&mut stubborn);

        // It outlasts the grace period and ends by `SIGKILL`, reaped.
        let started = Instant::now();
        stop_child(&mut stubborn);
        let took = started.elapsed();
        assert!(
            took >= STOP_GRACE && took < STOP_GRACE + KILL_SLACK,
            "{took:?}"
        );
        let status = stubborn.try_wait().expect("reaped").expect("exited");
        assert_eq!(status.signal(), Some(SIGKILL));
    }

    /// Waits until `child` prints its ready line, which it does only after
    /// installing its trap, so a signal sent afterwards finds it ignoring
    /// `SIGTERM`. Fails after `READY_TIMEOUT`, killing the child first.
    fn wait_for_ready_line(child: &mut Child) {
        // Read on a thread, since std has no read with a timeout.
        let stdout = child.stdout.take().expect("piped stdout");
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send(read.map(|_| line));
        });

        // Expect the line in time; otherwise end the child before failing.
        match receiver.recv_timeout(READY_TIMEOUT) {
            Ok(Ok(line)) => assert_eq!(line.trim_end(), READY_LINE),
            outcome => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the child did not get ready: {outcome:?}");
            }
        }
    }
}
