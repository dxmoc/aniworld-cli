//! Terminal I/O: ani-cli style status lines, fzf menus, line prompts with the
//! Python version's Ctrl+C behaviour, hidden input, and Enter-or-timeout waits.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Kind of output line: Info (bold blue, stdout), Warn (bold yellow, stdout),
/// Error (bold red, stderr), Plain (unstyled, stdout).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warn,
    Error,
    Plain,
}

/// What Ctrl+C at a prompt does: print a newline, then `message` (if any) as a
/// line of `kind`, then exit the process with `code`. Mirrors how the Python
/// version ended after KeyboardInterrupt at that prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abort {
    pub message: Option<(Kind, String)>,
    pub code: i32,
}

/// ani-cli style line: `\x1b[2K\r\x1b[<style>m<text>\x1b[0m` on a terminal, plain text otherwise.
pub fn styled(text: &str, style: &str, tty: bool) -> String {
    if tty { format!("\x1b[2K\r\x1b[{style}m{text}\x1b[0m") } else { text.to_string() }
}

fn emit(mut stream: impl Write + IsTerminal, style: &str, text: &str) {
    let line = if style.is_empty() { text.to_string() } else { styled(text, style, stream.is_terminal()) };
    let _ = writeln!(stream, "{line}");
    let _ = stream.flush();
}

/// Print one line of `kind` (styled when its stream is a terminal) and flush.
pub fn print_line(kind: Kind, text: &str) {
    match kind {
        Kind::Info => emit(io::stdout().lock(), "1;34", text),
        Kind::Warn => emit(io::stdout().lock(), "1;33", text),
        Kind::Error => emit(io::stderr().lock(), "1;31", text),
        Kind::Plain => emit(io::stdout().lock(), "", text),
    }
}

/// Write `text` to stdout as is (cursor control escapes) and flush.
pub fn raw(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

pub fn stdout_is_tty() -> bool {
    io::stdout().is_terminal()
}

pub fn stdin_is_tty() -> bool {
    io::stdin().is_terminal()
}

/// Columns of the terminal: `COLUMNS` if set, else the terminal's size, else 80.
pub fn terminal_width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|&c: &usize| c > 0)
        .or_else(os_width)
        .unwrap_or(80)
}

#[cfg(unix)]
fn os_width() -> Option<usize> {
    // SAFETY: TIOCGWINSZ only fills the winsize struct we pass.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut size) } == 0;
    (ok && size.ws_col > 0).then_some(size.ws_col as usize)
}

#[cfg(windows)]
fn os_width() -> Option<usize> {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    // SAFETY: the call only fills the struct we pass.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) } != 0;
    let width = (info.srWindow.Right - info.srWindow.Left + 1) as usize;
    (ok && width > 0).then_some(width)
}

/// fzf next to this executable (release archives ship it), else from PATH.
pub fn find_fzf() -> Option<PathBuf> {
    // Canonical, so a symlink in PATH still finds the fzf shipped next to the real binary.
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    exe.as_deref().and_then(Path::parent).and_then(bundled_fzf).or_else(|| crate::player::which("fzf"))
}

/// `<exe_dir>/fzf` (`fzf.exe` on Windows) if it is an executable file.
pub fn bundled_fzf(exe_dir: &Path) -> Option<PathBuf> {
    let path = exe_dir.join(if cfg!(windows) { "fzf.exe" } else { "fzf" });
    crate::player::is_executable(&path).then_some(path)
}

/// Show `labels` in fzf like ani-cli and return the picked index; None on Esc,
/// Ctrl+C or any fzf failure. Lines are `<index>\t<label with whitespace runs
/// flattened to one space>`; fzf gets exactly the options iterfzf passed:
/// `--prompt=<message> `, `--header=<header>` (only if non-empty), `--cycle`,
/// `--reverse`, `--delimiter=\t`, `--with-nth=2..`.
pub fn select(fzf: &Path, message: &str, labels: &[String], header: &str) -> Option<usize> {
    let mut cmd = Command::new(fzf);
    cmd.arg(format!("--prompt={message} "));
    if !header.is_empty() {
        cmd.arg(format!("--header={header}"));
    }
    cmd.args(["--cycle", "--reverse", "--delimiter=\t", "--with-nth=2.."]);
    let input: String = labels
        .iter()
        .enumerate()
        .map(|(i, label)| format!("{i}\t{}\n", label.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    let _mode = enter(Mode::Fzf);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    // fzf may exit before reading every line; the broken pipe does not matter then.
    let _ = child.stdin.take()?.write_all(input.as_bytes());
    let out = child.wait_with_output().ok()?;
    // 130 is Esc/Ctrl+C, anything but 0 and 1 is an fzf error.
    if !matches!(out.status.code(), Some(0 | 1)) {
        return None;
    }
    let picked = String::from_utf8_lossy(&out.stdout);
    let index: usize = picked.lines().next()?.trim_matches(['\r', '\n', '\0']).split('\t').next()?.parse().ok()?;
    (index < labels.len()).then_some(index)
}

/// Read a line after showing `prompt` (no newline added); the line without its
/// line ending; None on EOF. Ctrl+C runs `abort`.
pub fn read_line(prompt: &str, abort: Abort) -> Option<String> {
    let _mode = enter(Mode::Prompt(abort));
    // Python's input(): the prompt goes to stderr when stdin and stdout are both terminals, else to stdout.
    if stdin_is_tty() && stdout_is_tty() {
        let mut err = io::stderr().lock();
        let _ = err.write_all(prompt.as_bytes());
        let _ = err.flush();
    } else {
        raw(prompt);
    }
    read_stdin_line()
}

/// Like `read_line`, without echoing the input (getpass). Restores echo on every path, Ctrl+C included.
pub fn read_hidden(prompt: &str, abort: Abort) -> Option<String> {
    let _mode = enter(Mode::Prompt(abort));
    let mut err = io::stderr();
    let _ = write!(err, "{prompt}");
    let _ = err.flush();
    let hidden = echo_off();
    let line = read_stdin_line();
    if hidden {
        restore_echo();
        // The Enter key was not echoed either (getpass adds no newline on EOF).
        if line.is_some() {
            let _ = writeln!(err);
        }
    }
    line
}

/// One line from stdin on the calling thread, line ending removed; None on EOF or a read error.
fn read_stdin_line() -> Option<String> {
    let mut buf = Vec::new();
    match io::stdin().lock().read_until(b'\n', &mut buf) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if buf.ends_with(b"\n") {
                buf.pop();
            }
            if buf.ends_with(b"\r") {
                buf.pop();
            }
            Some(String::from_utf8_lossy(&buf).into_owned())
        }
    }
}

/// Wait up to `timeout` for Enter (true), other keys ignored; the typed line is
/// consumed so it does not reach a later prompt. Ctrl+C runs `abort`.
#[cfg(unix)]
pub fn wait_enter(timeout: Duration, abort: Abort) -> bool {
    let _mode = enter(Mode::Prompt(abort));
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let mut fd = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        let ms = left.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
        // The terminal is line-buffered: stdin turns readable once Enter is pressed.
        // SAFETY: one valid pollfd.
        if unsafe { libc::poll(&mut fd, 1, ms) } > 0 {
            read_stdin_line();
            return true;
        }
    }
}

/// Wait up to `timeout` for Enter (true), other keys ignored; the typed line is
/// consumed so it does not reach a later prompt. Ctrl+C runs `abort`.
#[cfg(windows)]
pub fn wait_enter(timeout: Duration, abort: Abort) -> bool {
    unsafe extern "C" {
        safe fn _kbhit() -> i32;
        safe fn _getwch() -> u16;
    }
    let _mode = enter(Mode::Prompt(abort.clone()));
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        while _kbhit() != 0 {
            match _getwch() {
                // Arrow and function keys come as two codes.
                0x00 | 0xe0 => {
                    _getwch();
                }
                0x03 => run_abort(&abort),
                0x0d | 0x0a => {
                    // _getwch does not echo.
                    raw("\n");
                    return true;
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// What Ctrl+C does right now.
#[derive(Clone)]
enum Mode {
    Idle,
    Prompt(Abort),
    Fzf,
}

static MODE: Mutex<Mode> = Mutex::new(Mode::Idle);

/// Pid of the running mpv, 0 while none runs.
pub(crate) static PLAYER: Mutex<u32> = Mutex::new(0);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Back to `Mode::Idle` when dropped.
struct ModeGuard;

fn enter(mode: Mode) -> ModeGuard {
    *lock(&MODE) = mode;
    ModeGuard
}

impl Drop for ModeGuard {
    fn drop(&mut self) {
        *lock(&MODE) = Mode::Idle;
    }
}

fn run_abort(abort: &Abort) -> ! {
    restore_echo();
    raw("\n");
    if let Some((kind, text)) = &abort.message {
        print_line(*kind, text);
    }
    std::process::exit(abort.code)
}

/// Install the Ctrl+C handler once at start: at a prompt it runs that prompt's
/// `Abort`; while fzf runs it does nothing (fzf handles the key); otherwise it
/// prints a newline and `goodbye`, and exits with 130.
pub fn install_interrupt_handler() {
    // A second call fails with MultipleHandlers; the first handler stays.
    let _ = ctrlc::set_handler(|| {
        let mode = lock(&MODE).clone();
        match mode {
            Mode::Fzf => {}
            Mode::Prompt(abort) => run_abort(&abort),
            Mode::Idle => {
                // Held until exit: once mpv ends, the main thread must not go on to an error line or a menu.
                let _player = lock(&PLAYER);
                #[cfg(windows)]
                kill_player(*_player);
                run_abort(&Abort { message: Some((Kind::Plain, crate::t!("goodbye"))), code: 130 })
            }
        }
    });
}

/// End the running mpv: on Windows it is a GUI program and gets no console Ctrl+C
/// (Python's subprocess.run killed it). Unix terminals send SIGINT to mpv themselves.
#[cfg(windows)]
fn kill_player(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    if pid == 0 {
        return;
    }
    // SAFETY: plain process calls on a handle we close again. `play` holds the
    // child's own handle until it clears PLAYER, so the pid cannot be reused.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
}

#[cfg(unix)]
type Echo = libc::termios;
#[cfg(windows)]
type Echo = u32;

/// The terminal state before `echo_off`, while hidden input is active.
static ECHO: Mutex<Option<Echo>> = Mutex::new(None);

/// Turn echo off; false if stdin is no terminal. Saves the old state first so
/// a Ctrl+C at any point can restore it.
#[cfg(unix)]
fn echo_off() -> bool {
    // Held throughout, so the Ctrl+C handler never sees echo off without the saved state.
    let mut echo = lock(&ECHO);
    // SAFETY: tcgetattr/tcsetattr on fd 0 with valid termios structs.
    unsafe {
        let mut saved: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut saved) != 0 {
            return false;
        }
        *echo = Some(saved);
        let mut quiet = saved;
        quiet.c_lflag &= !libc::ECHO;
        libc::tcsetattr(0, libc::TCSAFLUSH, &quiet);
    }
    true
}

#[cfg(unix)]
fn set_echo(saved: Echo) {
    // SAFETY: restores a termios read by tcgetattr.
    unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &saved) };
}

#[cfg(windows)]
fn echo_off() -> bool {
    use windows_sys::Win32::System::Console::{
        ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
    };
    // Held throughout, so the Ctrl+C handler never sees echo off without the saved state.
    let mut echo = lock(&ECHO);
    // SAFETY: console mode calls on the process's stdin handle.
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        *echo = Some(mode);
        SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT);
    }
    true
}

#[cfg(windows)]
fn set_echo(saved: Echo) {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode};
    // SAFETY: restores a mode read by GetConsoleMode.
    unsafe { SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), saved) };
}

fn restore_echo() {
    let mut echo = lock(&ECHO);
    if let Some(saved) = echo.take() {
        set_echo(saved);
    }
}

/// Turn on ANSI escape processing on Windows consoles; no-op elsewhere.
pub fn enable_ansi() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{
            ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
            SetConsoleMode,
        };
        for id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: console mode calls on the process's own handles.
            unsafe {
                let handle = GetStdHandle(id);
                let mut mode = 0;
                if GetConsoleMode(handle, &mut mode) != 0 {
                    SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
                }
            }
        }
    }
}
