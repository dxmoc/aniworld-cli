use std::path::Path;

use aniworld_cli::term::{self, bundled_fzf, styled};

#[test]
fn styled_on_a_terminal_and_plain_otherwise() {
    assert_eq!(styled("Searching...", "1;34", true), "\x1b[2K\r\x1b[1;34mSearching...\x1b[0m");
    assert_eq!(styled("Searching...", "1;34", false), "Searching...");
}

#[test]
fn select_without_fzf_returns_none() {
    let labels = ["a".to_string(), "b".to_string()];
    assert_eq!(term::select(Path::new("/nonexistent/fzf"), "x", &labels, ""), None);
}

#[cfg(unix)]
mod unix {
    use std::ffi::CStr;
    use std::fs::{self, File};
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    use aniworld_cli::term::{self, Abort, Kind, bundled_fzf};

    /// Held while writing and running a script and around every spawn: a script
    /// still open for writing in another thread's forked child fails with ETXTBSY.
    static SPAWN: Mutex<()> = Mutex::new(());

    fn spawn_lock() -> MutexGuard<'static, ()> {
        SPAWN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_exe(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// What the fake fzf saw, and what `select` returned.
    struct Fzf {
        argv: Vec<String>,
        stdin: String,
        picked: Option<usize>,
    }

    /// Run `term::select` against a shell script that records its argv and
    /// stdin, prints `reply` (a printf format) and exits with `code`.
    fn fzf(labels: &[&str], header: &str, reply: &str, code: i32) -> Fzf {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display();
        let script = dir.path().join("fzf");
        let labels: Vec<String> = labels.iter().map(|l| l.to_string()).collect();
        let picked = {
            let _lock = spawn_lock();
            write_exe(
                &script,
                &format!(
                    "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\0' \"$a\"; done > '{d}/argv'\ncat > '{d}/stdin'\nprintf '{reply}'\nexit {code}\n"
                ),
            );
            term::select(&script, "Select anime:", &labels, header)
        };
        let argv = fs::read_to_string(dir.path().join("argv")).unwrap();
        Fzf {
            argv: argv.split_terminator('\0').map(String::from).collect(),
            stdin: fs::read_to_string(dir.path().join("stdin")).unwrap(),
            picked,
        }
    }

    #[test]
    fn select_maps_duplicate_labels_by_index() {
        let run = fzf(&["Same", "Same"], "", "1\\tSame\\n", 0);
        assert_eq!(run.picked, Some(1));
        assert_eq!(run.stdin, "0\tSame\n1\tSame\n");
        assert_eq!(run.argv[0], "--prompt=Select anime: ");
        assert!(run.argv.contains(&"--reverse".to_string()));
    }

    #[test]
    fn select_flattens_whitespace_fzf_cannot_take() {
        let run = fzf(&["a\tb\nc", "d"], "", "0\\ta b c\\n", 0);
        assert_eq!(run.stdin, "0\ta b c\n1\td\n");
        assert_eq!(run.picked, Some(0));
    }

    #[test]
    fn select_abort_returns_none() {
        assert_eq!(fzf(&["a", "b"], "", "0\\ta\\n", 130).picked, None);
        assert_eq!(fzf(&["a", "b"], "", "", 1).picked, None);
    }

    #[test]
    fn select_passes_the_iterfzf_command_line() {
        let run = fzf(&["a", "b"], "2 errors", "", 1);
        assert_eq!(
            run.argv,
            [
                "--prompt=Select anime: ",
                "--header=2 errors",
                "--cycle",
                "--reverse",
                "--delimiter=\t",
                "--with-nth=2.."
            ]
        );
        let run = fzf(&["a", "b"], "", "", 1);
        assert_eq!(run.argv, ["--prompt=Select anime: ", "--cycle", "--reverse", "--delimiter=\t", "--with-nth=2.."]);
    }

    #[test]
    fn select_reads_output_only_for_exit_0_and_1() {
        assert_eq!(fzf(&["a", "b"], "", "1\\tb\\n", 0).picked, Some(1));
        assert_eq!(fzf(&["a", "b"], "", "1\\tb\\n", 1).picked, Some(1));
        assert_eq!(fzf(&["a", "b"], "", "1\\tb\\n", 2).picked, None);
        assert_eq!(fzf(&["a", "b"], "", "1\\tb\\n", 130).picked, None);
        assert_eq!(fzf(&["a", "b"], "", "7\\tb\\n", 0).picked, None, "index out of range");
    }

    #[test]
    fn bundled_fzf_must_be_executable() {
        let exe_dir = tempfile::tempdir().unwrap();
        let fzf = exe_dir.path().join("fzf");
        write_exe(&fzf, "");
        assert_eq!(bundled_fzf(exe_dir.path()), Some(fzf.clone()));
        // Not executable: skipped, like shutil.which.
        fs::set_permissions(&fzf, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(bundled_fzf(exe_dir.path()), None);
    }

    // --- The real terminal code, run in a child copy of this test binary ------

    const CHILD: &str = "ANIWORLD_TERM_TEST_CHILD";

    /// Entry point for the child process; does nothing in a normal test run.
    #[test]
    fn child() {
        let Ok(what) = std::env::var(CHILD) else { return };
        let abort = Abort { message: Some((Kind::Error, "bye".into())), code: 7 };
        term::install_interrupt_handler();
        match what.as_str() {
            "wait" => {
                let start = Instant::now();
                let hit = term::wait_enter(Duration::from_millis(400), abort);
                term::raw(&format!("<hit={hit} ms={}>", start.elapsed().as_millis()));
                if hit {
                    let mut rest = String::new();
                    std::io::stdin().read_line(&mut rest).unwrap();
                    term::raw(&format!("<rest={rest:?}>"));
                }
            }
            "prompt" => {
                term::read_line("ready>", abort);
            }
            "hidden" => {
                term::raw("go>");
                let line = term::read_hidden("ready>", abort);
                term::raw(&format!("<line={line:?}>"));
            }
            "idle" => {
                term::raw("ready>");
                std::thread::sleep(Duration::from_secs(10));
            }
            other => panic!("unknown child mode {other}"),
        }
    }

    fn spawn_child(what: &str, stdin: Stdio, stdout: Stdio) -> Child {
        let _lock = spawn_lock();
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "unix::child", "--nocapture", "--test-threads=1", "-q"])
            .env(CHILD, what)
            .stdin(stdin)
            .stdout(stdout)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Read `stream` until `marker` has appeared; what was read.
    fn read_until(stream: &mut impl Read, marker: &str) -> String {
        let mut seen = Vec::new();
        let mut byte = [0u8];
        while !String::from_utf8_lossy(&seen).contains(marker) {
            assert_eq!(
                stream.read(&mut byte).unwrap(),
                1,
                "child ended before {marker:?}: {}",
                String::from_utf8_lossy(&seen)
            );
            seen.push(byte[0]);
        }
        String::from_utf8_lossy(&seen).into_owned()
    }

    fn read_rest(stream: Option<impl Read>) -> String {
        let mut text = String::new();
        stream.unwrap().read_to_string(&mut text).unwrap();
        text
    }

    fn interrupt(child: &Child) {
        // SAFETY: plain kill(2) on our own child.
        assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    }

    #[test]
    fn wait_enter_posix() {
        let mut child = spawn_child("wait", Stdio::piped(), Stdio::piped());
        child.stdin.take().unwrap().write_all(b"abc\nnext\n").unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("<hit=true"), "{text}");
        // The line is consumed, not left for the search prompt.
        assert!(text.contains("<rest=\"next\\n\">"), "{text}");

        let mut child = spawn_child("wait", Stdio::piped(), Stdio::piped());
        let stdin = child.stdin.take().unwrap();
        let text = read_rest(child.stdout.take());
        drop(stdin);
        assert!(child.wait().unwrap().success());
        let ms: u64 = text.split("ms=").nth(1).unwrap().split('>').next().unwrap().parse().unwrap();
        assert!(text.contains("<hit=false") && (400..3000).contains(&ms), "{text}");
    }

    #[test]
    fn ctrl_c_at_a_prompt_runs_its_abort() {
        let mut child = spawn_child("prompt", Stdio::piped(), Stdio::piped());
        let _stdin = child.stdin.take();
        let mut stdout = child.stdout.take().unwrap();
        read_until(&mut stdout, "ready>");
        interrupt(&child);
        assert_eq!(child.wait().unwrap().code(), Some(7));
        assert_eq!(read_rest(Some(stdout)), "\n");
        assert_eq!(read_rest(child.stderr.take()), "bye\n");
    }

    #[test]
    fn prompt_goes_to_stderr_when_stdin_and_stdout_are_terminals() {
        let (mut master, slave) = pty();
        let child = spawn_child("prompt", Stdio::from(slave.try_clone().unwrap()), Stdio::from(slave));
        master.write_all(b"x\n").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr), "ready>");
    }

    #[test]
    fn ctrl_c_elsewhere_says_goodbye() {
        let mut child = spawn_child("idle", Stdio::null(), Stdio::piped());
        let mut stdout = child.stdout.take().unwrap();
        read_until(&mut stdout, "ready>");
        interrupt(&child);
        assert_eq!(child.wait().unwrap().code(), Some(130));
        assert_eq!(read_rest(Some(stdout)), "\nSee you, Space Cowboy...\n");
    }

    /// A pseudo terminal: (master, slave).
    fn pty() -> (File, File) {
        // SAFETY: standard posix_openpt sequence; every fd is checked and owned by a File.
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(master >= 0);
            let master = File::from_raw_fd(master);
            assert_eq!(libc::grantpt(master.as_raw_fd()), 0);
            assert_eq!(libc::unlockpt(master.as_raw_fd()), 0);
            // ptsname uses a static buffer; the lock keeps parallel tests off it.
            let name = {
                let _lock = spawn_lock();
                CStr::from_ptr(libc::ptsname(master.as_raw_fd())).to_owned()
            };
            let slave = libc::open(name.as_ptr(), libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
            assert!(slave >= 0);
            (master, File::from_raw_fd(slave))
        }
    }

    fn echo_on(tty: &File) -> bool {
        // SAFETY: tcgetattr fills the struct we pass.
        let mut attrs: libc::termios = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::tcgetattr(tty.as_raw_fd(), &mut attrs) }, 0);
        attrs.c_lflag & libc::ECHO != 0
    }

    /// Start a hidden read on a pty and wait until echo is off.
    fn hidden_child() -> (Child, File, File, String) {
        let (master, slave) = pty();
        assert!(echo_on(&slave));
        let mut child = spawn_child("hidden", Stdio::from(slave.try_clone().unwrap()), Stdio::piped());
        read_until(child.stdout.as_mut().unwrap(), "go>");
        let prompt = read_until(child.stderr.as_mut().unwrap(), "ready>");
        let deadline = Instant::now() + Duration::from_secs(5);
        while echo_on(&slave) {
            assert!(Instant::now() < deadline, "echo was never turned off");
            std::thread::sleep(Duration::from_millis(10));
        }
        (child, master, slave, prompt)
    }

    #[test]
    fn read_hidden_turns_echo_off_and_back_on() {
        let (child, mut master, slave, prompt) = hidden_child();
        assert!(prompt.ends_with("ready>"), "the prompt goes to stderr");
        master.write_all(b"s3cret\n").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("<line=Some(\"s3cret\")>"));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "\n", "newline for the unechoed Enter");
        assert!(echo_on(&slave));
    }

    #[test]
    fn ctrl_c_at_a_hidden_prompt_restores_echo() {
        let (mut child, _master, slave, _) = hidden_child();
        interrupt(&child);
        assert_eq!(child.wait().unwrap().code(), Some(7));
        assert!(echo_on(&slave));
        assert_eq!(read_rest(child.stdout.take()), "\n");
        assert_eq!(read_rest(child.stderr.take()), "bye\n");
    }
}

#[test]
fn bundled_fzf_finds_nothing_in_an_empty_dir() {
    assert_eq!(bundled_fzf(tempfile::tempdir().unwrap().path()), None);
}
