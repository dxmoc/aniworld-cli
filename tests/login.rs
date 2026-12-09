//! `--login` / `--logout` and the countdown, against a fake terminal and site.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
use std::path::{Path, PathBuf};
use std::time::Duration;

use aniworld_cli::args::Args;
use aniworld_cli::auth;
use aniworld_cli::config::{Prefs, Settings};
use aniworld_cli::login::{self, Io};
use aniworld_cli::term::{Abort, Kind};

const TOKEN: &str = "s3cr3t-remember-token-value";
const ENC: &str = "eyJpdiI6IkFiQyJ9%3D%3D";

/// A key during the countdown: the one-second wait times out, Enter, or Ctrl+C.
enum Key {
    Timeout,
    Enter,
    CtrlC,
}

/// Stands in for `std::process::exit(code)` from a Ctrl+C abort.
struct Exit(i32);

struct Fake {
    state_dir: PathBuf,
    input: Option<String>,
    verified: Option<bool>,
    stdin_tty: bool,
    stdout_tty: bool,
    keys: VecDeque<Key>,
    out: String,
    prompts: Vec<String>,
    checked: Vec<String>,
    waits: Vec<Duration>,
    aborts: Vec<Abort>,
    /// The token the CLI would use, once per start.
    started: Vec<Option<String>>,
}

impl Fake {
    fn new(state_dir: &Path, input: &str) -> Fake {
        Fake {
            state_dir: state_dir.to_path_buf(),
            input: Some(input.to_string()),
            verified: Some(true),
            stdin_tty: false,
            stdout_tty: false,
            keys: VecDeque::new(),
            out: String::new(),
            prompts: Vec::new(),
            checked: Vec::new(),
            waits: Vec::new(),
            aborts: Vec::new(),
            started: Vec::new(),
        }
    }

    fn tty(mut self, keys: impl IntoIterator<Item = Key>) -> Fake {
        self.stdin_tty = true;
        self.stdout_tty = true;
        self.keys = keys.into_iter().collect();
        self
    }

    fn settings(&self) -> Settings {
        Settings {
            base_url: "https://aniworld.to".into(),
            user_agent: "test-agent".into(),
            prefs: Prefs::default(),
            state_dir: self.state_dir.clone(),
        }
    }

    /// `main(argv)`: the exit code, also when a Ctrl+C abort ends the process.
    fn main(&mut self, args: Args) -> i32 {
        let settings = self.settings();
        match catch_unwind(AssertUnwindSafe(|| login::run(&args, &settings, None, self))) {
            Ok(code) => code,
            Err(payload) => {
                payload.downcast::<Exit>().map(|exit| exit.0).unwrap_or_else(|p| std::panic::resume_unwind(p))
            }
        }
    }

    fn login(&mut self) -> i32 {
        self.main(Args { login: true, ..Args::default() })
    }

    fn logout(&mut self) -> i32 {
        self.main(Args { logout: true, ..Args::default() })
    }
}

impl Io for Fake {
    fn line(&mut self, kind: Kind, text: &str) {
        assert_eq!(kind, Kind::Plain, "Python printed these lines unstyled");
        self.out.push_str(text);
        self.out.push('\n');
    }
    fn raw(&mut self, text: &str) {
        self.out.push_str(text);
    }
    fn read_hidden(&mut self, prompt: &str, abort: Abort) -> Option<String> {
        self.prompts.push(prompt.to_string());
        self.aborts.push(abort);
        self.input.clone()
    }
    fn check_token(&mut self, _settings: &Settings, token: &str) -> Option<bool> {
        self.checked.push(token.to_string());
        self.verified
    }
    fn stdin_tty(&self) -> bool {
        self.stdin_tty
    }
    fn stdout_tty(&self) -> bool {
        self.stdout_tty
    }
    fn wait_enter(&mut self, timeout: Duration, abort: Abort) -> bool {
        self.waits.push(timeout);
        match self.keys.pop_front().unwrap_or(Key::Timeout) {
            Key::Timeout => false,
            Key::Enter => true,
            Key::CtrlC => {
                self.aborts.push(abort.clone());
                panic_any(Exit(abort.code))
            }
        }
    }
    fn run_cli(&mut self, _args: &Args) -> i32 {
        self.started.push(auth::load_token(None, &self.state_dir));
        0
    }
}

fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn login_reads_with_getpass_and_saves() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN);
    assert_eq!(fake.login(), 0);
    assert!(fake.out.contains("remember_token") && fake.out.contains("F12"));
    assert!(fake.prompts[0].contains("hidden"));
    assert!(!fake.out.contains(TOKEN));
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(TOKEN));
    assert!(dir.path().join("token").exists());
    assert_eq!(fake.aborts[0], Abort { message: Some((Kind::Plain, "Aborted.".into())), code: 130 });
}

#[test]
fn login_empty_input_saves_nothing() {
    let dir = tmp();
    assert_eq!(Fake::new(dir.path(), "  ").login(), 1);
    assert!(!dir.path().join("token").exists());
}

#[test]
fn login_eof_aborts() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), "");
    fake.input = None;
    assert_eq!(fake.login(), 130);
    assert!(fake.out.ends_with("\nAborted.\n"));
    assert!(fake.checked.is_empty());
}

#[test]
fn logout() {
    let dir = tmp();
    auth::save_token(dir.path(), TOKEN).unwrap();
    let mut fake = Fake::new(dir.path(), "");
    assert_eq!(fake.logout(), 0);
    assert!(fake.out.contains("Logged out. Deleted token ********************value"));
    assert!(!fake.out.contains(TOKEN));
    assert!(!dir.path().join("token").exists());
    let mut again = Fake::new(dir.path(), "");
    assert_eq!(again.logout(), 0);
    assert!(again.out.contains("No saved token"));
    assert!(again.started.is_empty());
}

#[test]
fn logout_warns_about_env_token() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), "");
    let settings = fake.settings();
    let args = Args { logout: true, ..Args::default() };
    assert_eq!(login::run(&args, &settings, Some(" x "), &mut fake), 0);
    assert!(fake.out.contains("ANIWORLD_TOKEN is still set"));
    let mut blank = Fake::new(dir.path(), "");
    assert_eq!(login::run(&args, &settings, Some("  "), &mut blank), 0);
    assert!(!blank.out.contains("ANIWORLD_TOKEN"));
}

#[test]
fn login_saves_normalized() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), &format!("  remember_token=\"{ENC}\"; path=/\n"));
    assert_eq!(fake.login(), 0);
    assert_eq!(std::fs::read_to_string(dir.path().join("token")).unwrap(), ENC);
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(ENC));
    assert_eq!(fake.checked, [ENC]);
}

#[test]
fn login_rejects_spaces() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), "remember_token\tabc def\taniworld.to");
    assert_eq!(fake.login(), 1);
    assert!(fake.out.contains("contains spaces"));
    assert!(!dir.path().join("token").exists());
}

#[test]
fn login_save_failure_is_reported() {
    let dir = tmp();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "x").unwrap();
    let mut fake = Fake::new(&blocker.join("sub"), ENC);
    assert_eq!(fake.login(), 1);
    assert!(fake.out.contains("Could not save the token"));
    assert!(!fake.out.contains(ENC));
    assert!(!fake.out.contains("os error"), "the reason reads like Python's strerror: {}", fake.out);
}

#[test]
fn login_text_mentions_german_names_and_readme() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), "");
    fake.login();
    assert!(fake.out.contains("Application (Anwendung)"));
    assert!(fake.out.contains("Storage (Web-Speicher)"));
    assert!(fake.out.contains("Value (Wert)"));
    assert!(fake.out.contains("#log-in-fixes-the-captcha"));
    assert!(fake.out.contains("1. Log in at https://aniworld.to in your browser."));
    assert!(fake.out.contains("> Cookies > aniworld.to (Chrome, Edge)"));
}

#[test]
fn login_verified_token_is_saved() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN);
    assert_eq!(fake.login(), 0);
    assert!(fake.out.contains("Checking the token with aniworld.to..."));
    let saved = format!(
        "Logged in. Token ********************value verified and saved to {}",
        dir.path().join("token").display()
    );
    assert!(fake.out.contains(&saved), "{}", fake.out);
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(TOKEN));
    assert!(!fake.out.contains(TOKEN));
}

#[test]
fn login_rejected_token_is_not_saved() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN);
    fake.verified = Some(false);
    assert_eq!(fake.login(), 1);
    let out = &fake.out;
    assert!(out.contains("aniworld.to rejected token ********************value"));
    assert!(out.contains("\"log out everywhere\"") && out.contains("Nothing saved"));
    assert!(out.contains("Copy remember_token from your browser again."));
    assert!(out.contains(
        "If your browser still shows you as logged in, log out there and log in again, then copy remember_token again."
    ));
    assert!(!dir.path().join("token").exists());
    assert!(!out.contains(TOKEN));
}

#[test]
fn login_rejected_keeps_old_token() {
    let dir = tmp();
    auth::save_token(dir.path(), "old-good-token").unwrap();
    let mut fake = Fake::new(dir.path(), TOKEN);
    fake.verified = Some(false);
    assert_eq!(fake.login(), 1);
    assert_eq!(auth::saved_token(dir.path()).as_deref(), Some("old-good-token"));
}

#[test]
fn login_unverifiable_saves_with_warning() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN);
    fake.verified = None;
    assert_eq!(fake.login(), 0);
    assert!(fake.out.contains("Could not verify the token with aniworld.to right now"));
    let saved = format!("Token ********************value saved to {} anyway.", dir.path().join("token").display());
    assert!(fake.out.contains(&saved), "{}", fake.out);
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(TOKEN));
    assert!(!fake.out.contains(TOKEN));
}

#[test]
fn login_counts_down_then_starts() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN).tty([]);
    assert_eq!(fake.login(), 0);
    assert_eq!(fake.waits, [Duration::from_secs(1); 5]);
    for left in (1..=5).rev() {
        assert!(
            fake.out.contains(&format!("\r\x1b[2KStarting aniworld-cli in {left}... (Enter: start now, Ctrl+C: quit)"))
        );
    }
    assert!(fake.out.ends_with("Ctrl+C: quit)\n"));
    assert_eq!(fake.started, [Some(TOKEN.to_string())]);
}

#[test]
fn login_enter_starts_at_once() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN).tty([Key::Timeout, Key::Enter]);
    assert_eq!(fake.login(), 0);
    assert_eq!(fake.waits.len(), 2);
    assert!(!fake.out.contains("Starting aniworld-cli in 3"));
    assert_eq!(fake.started, [Some(TOKEN.to_string())]);
}

#[test]
fn login_ctrl_c_quits_cleanly() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN).tty([Key::Timeout, Key::CtrlC]);
    assert_eq!(fake.login(), 0);
    assert_eq!(fake.aborts.last(), Some(&Abort { message: None, code: 0 }));
    assert!(fake.started.is_empty());
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(TOKEN));
}

#[test]
fn login_unverified_also_starts() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN).tty([Key::Enter]);
    fake.verified = None;
    assert_eq!(fake.login(), 0);
    assert!(fake.out.contains("saved to") && fake.out.contains("anyway."));
    assert_eq!(fake.started, [Some(TOKEN.to_string())]);
}

#[test]
fn login_without_terminal_does_not_start() {
    for (stdin, stdout) in [(false, true), (true, false), (false, false)] {
        let dir = tmp();
        let mut fake = Fake::new(dir.path(), TOKEN);
        fake.stdin_tty = stdin;
        fake.stdout_tty = stdout;
        assert_eq!(fake.login(), 0);
        assert!(fake.waits.is_empty() && fake.started.is_empty());
        assert!(!fake.out.contains("Starting aniworld-cli"));
    }
}

#[test]
fn login_rejected_does_not_start() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN).tty([]);
    fake.verified = Some(false);
    assert_eq!(fake.login(), 1);
    assert!(fake.waits.is_empty() && fake.started.is_empty());
}

#[test]
fn no_flag_runs_the_cli() {
    let dir = tmp();
    let mut fake = Fake::new(dir.path(), TOKEN);
    assert_eq!(fake.main(Args::default()), 0);
    assert_eq!(fake.started, [None]);
    assert!(fake.out.is_empty() && fake.prompts.is_empty());
}
