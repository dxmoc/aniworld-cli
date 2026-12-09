//! `--login`, `--logout` and the start of the interactive CLI. Port of
//! `__main__._login`, `_logout`, `_countdown` and the dispatch in `main`.
//! All terminal and network access goes through `Io`, so tests run it with a fake.

use std::time::Duration;

use crate::args::Args;
use crate::auth;
use crate::config::Settings;
use crate::t;
use crate::term::{Abort, Kind};

pub trait Io {
    /// One output line (`term::print_line`).
    fn line(&mut self, kind: Kind, text: &str);
    /// Raw text to stdout (`term::raw`).
    fn raw(&mut self, text: &str);
    /// Hidden line input (`term::read_hidden`); None on EOF.
    fn read_hidden(&mut self, prompt: &str, abort: Abort) -> Option<String>;
    /// `auth::check_token` against the configured site.
    fn check_token(&mut self, settings: &Settings, token: &str) -> Option<bool>;
    fn stdin_tty(&self) -> bool;
    fn stdout_tty(&self) -> bool;
    /// `term::wait_enter`: true on Enter, false on timeout; Ctrl+C runs `abort`.
    fn wait_enter(&mut self, timeout: Duration, abort: Abort) -> bool;
    /// `cli::run` with the real dependencies.
    fn run_cli(&mut self, args: &Args) -> i32;
}

/// Python `main` after parsing: `--login` (then start the CLI after a
/// countdown when on a terminal), `--logout`, else the CLI. `env_token` is
/// the value of ANIWORLD_TOKEN. Returns the exit code.
pub fn run(args: &Args, settings: &Settings, env_token: Option<&str>, io: &mut dyn Io) -> i32 {
    if args.login {
        let code = login(settings, io);
        if code != 0 || !(io.stdin_tty() && io.stdout_tty()) {
            return code;
        }
        countdown(code, io);
    }
    if args.logout {
        return logout(settings, env_token, io);
    }
    io.run_cli(args)
}

/// Read the user's remember_token without echo, check it with the site and save it.
fn login(settings: &Settings, io: &mut dyn Io) -> i32 {
    let base = &settings.base_url;
    let host = url::Url::parse(base).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| base.clone());
    io.line(Kind::Plain, &t!("login_steps", base, host));
    let abort = Abort { message: Some((Kind::Plain, t!("aborted"))), code: 130 };
    let Some(raw) = io.read_hidden(&t!("login_prompt"), abort) else {
        io.line(Kind::Plain, "");
        io.line(Kind::Plain, &t!("aborted"));
        return 130;
    };
    let token = auth::normalize_token(&raw);
    if let Some(problem) = auth::validate_token(&token) {
        io.line(Kind::Plain, &t!(problem));
        return 1;
    }
    let masked = auth::mask_token(&token);
    io.line(Kind::Plain, &t!("login_checking"));
    let verified = io.check_token(settings, &token);
    if verified == Some(false) {
        io.line(Kind::Plain, &t!("login_rejected", masked));
        return 1;
    }
    let path = match auth::save_token(&settings.state_dir, &token) {
        Ok(path) => path,
        Err(err) => {
            let file = auth::token_file(&settings.state_dir);
            io.line(Kind::Plain, &t!("login_save_failed", file.display(), strerror(&err)));
            return 1;
        }
    };
    let key = if verified == Some(true) { "login_saved" } else { "login_unverified" };
    io.line(Kind::Plain, &t!(key, masked, path.display()));
    0
}

/// Python's `OSError.strerror`: the message without Rust's " (os error N)" suffix.
fn strerror(err: &std::io::Error) -> String {
    let text = err.to_string();
    match text.rfind(" (os error ") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

/// Count down in place before starting the CLI; Enter starts at once, Ctrl+C
/// ends the process with the login's exit code.
fn countdown(code: i32, io: &mut dyn Io) {
    for left in (1..=5).rev() {
        io.raw(&format!("\r\x1b[2K{}", t!("login_start_countdown", left)));
        if io.wait_enter(Duration::from_secs(1), Abort { message: None, code }) {
            return;
        }
    }
    io.raw("\n");
}

fn logout(settings: &Settings, env_token: Option<&str>, io: &mut dyn Io) -> i32 {
    let saved = auth::saved_token(&settings.state_dir).unwrap_or_default();
    if auth::delete_token(&settings.state_dir) {
        io.line(Kind::Plain, &t!("logout_done", auth::mask_token(&saved)));
    } else {
        io.line(Kind::Plain, &t!("logout_none"));
    }
    if env_token.is_some_and(|v| !v.trim().is_empty()) {
        io.line(Kind::Plain, &t!("logout_env_set"));
    }
    0
}
