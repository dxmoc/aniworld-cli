//! Terminal I/O: ani-cli style status lines, fzf menus, line prompts with the
//! Python version's Ctrl+C behaviour, hidden input, and Enter-or-timeout waits.

use std::path::{Path, PathBuf};
use std::time::Duration;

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
    let _ = (text, style, tty);
    todo!()
}

/// Print one line of `kind` (styled when its stream is a terminal) and flush.
pub fn print_line(kind: Kind, text: &str) {
    let _ = (kind, text);
    todo!()
}

/// Write `text` to stdout as is (cursor control escapes) and flush.
pub fn raw(text: &str) {
    let _ = text;
    todo!()
}

pub fn stdout_is_tty() -> bool {
    todo!()
}

pub fn stdin_is_tty() -> bool {
    todo!()
}

/// Columns of the terminal: `COLUMNS` if set, else the terminal's size, else 80.
pub fn terminal_width() -> usize {
    todo!()
}

/// fzf next to this executable (release archives ship it), else from PATH.
pub fn find_fzf() -> Option<PathBuf> {
    todo!()
}

/// Show `labels` in fzf like ani-cli and return the picked index; None on Esc,
/// Ctrl+C or any fzf failure. Lines are `<index>\t<label with whitespace runs
/// flattened to one space>`; fzf gets exactly the options iterfzf passed:
/// `--prompt=<message> `, `--header=<header>` (only if non-empty), `--cycle`,
/// `--reverse`, `--delimiter=\t`, `--with-nth=2..`.
pub fn select(fzf: &Path, message: &str, labels: &[String], header: &str) -> Option<usize> {
    let _ = (fzf, message, labels, header);
    todo!()
}

/// Read a line after showing `prompt` (no newline added); the line without its
/// line ending; None on EOF. Ctrl+C runs `abort`.
pub fn read_line(prompt: &str, abort: Abort) -> Option<String> {
    let _ = (prompt, abort);
    todo!()
}

/// Like `read_line`, without echoing the input (getpass). Restores echo on every path, Ctrl+C included.
pub fn read_hidden(prompt: &str, abort: Abort) -> Option<String> {
    let _ = (prompt, abort);
    todo!()
}

/// Wait up to `timeout` for Enter (true), other keys ignored; the typed line is
/// consumed so it does not reach a later prompt. Ctrl+C runs `abort`.
pub fn wait_enter(timeout: Duration, abort: Abort) -> bool {
    let _ = (timeout, abort);
    todo!()
}

/// Install the Ctrl+C handler once at start: at a prompt it runs that prompt's
/// `Abort`; while fzf runs it does nothing (fzf handles the key); otherwise it
/// prints a newline and `goodbye`, and exits with 130.
pub fn install_interrupt_handler() {
    todo!()
}

/// Turn on ANSI escape processing on Windows consoles; no-op elsewhere.
pub fn enable_ansi() {
    todo!()
}
