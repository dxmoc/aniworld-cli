//! Interactive flow (fzf menus in the style of ani-cli). Port of
//! `aniworld_cli/cli.py`: search -> series -> season/episode -> resolve by
//! language+hoster priority -> mpv, then next/replay/previous/select/quit.
//! `--no-menu` and `--episode` allow a non-interactive run; `--debug` resolves
//! and prints the stream without starting mpv.
//!
//! Every side effect goes through `Deps`, so the whole flow runs in tests
//! against fakes; `real::RealDeps` is the production implementation.

use std::io;
use std::path::PathBuf;

use crate::args::Args;
use crate::config::Settings;
use crate::http::Error;
use crate::models::{Episode, Hoster, Series, Stream};
use crate::player::PlayerNotFound;
use crate::term::{Abort, Kind};

pub trait Deps {
    // Site
    fn search(&mut self, query: &str) -> Result<Vec<Series>, Error>;
    fn list_seasons(&mut self, series: &Series) -> Result<Vec<u32>, Error>;
    fn list_episodes(&mut self, series: &Series, season: u32) -> Result<Vec<Episode>, Error>;
    fn list_hosters(&mut self, episode: &Episode) -> Result<Vec<Hoster>, Error>;
    /// Resolve a live stream; the implementation prints the resolver's status
    /// lines as Info lines while it works (Python passed `report=info`).
    fn resolve_stream(&mut self, hosters: &[Hoster], language: Option<&str>) -> Result<Option<Stream>, Error>;

    // Terminal
    /// One output line (styled per `term::print_line`).
    fn line(&mut self, kind: Kind, text: &str);
    /// Raw text to stdout (cursor save/restore and clear escapes).
    fn raw(&mut self, text: &str);
    fn stdout_tty(&self) -> bool;
    fn stdin_tty(&self) -> bool;
    fn terminal_width(&self) -> usize;
    /// fzf menu over `labels` (only called with two or more); picked index or None.
    fn select(&mut self, message: &str, labels: &[String], header: &str) -> Option<usize>;
    fn fzf_available(&self) -> bool;
    /// Line input; None on EOF. Ctrl+C runs `abort` in the real terminal.
    fn read_line(&mut self, prompt: &str, abort: Abort) -> Option<String>;

    // Player and browser
    /// Whether mpv can be found (`--player` or bundled or PATH).
    fn find_player(&self) -> bool;
    fn play(&mut self, stream: &Stream, title: &str, extra: &[String]) -> Result<i32, PlayerNotFound>;
    /// False on Linux without DISPLAY/WAYLAND_DISPLAY (a console browser would take over the terminal).
    fn has_display(&self) -> bool;
    /// Open `url` in the default browser; false when no browser is usable.
    fn open_browser(&mut self, url: &str) -> bool;

    // Update
    fn newer_release(&mut self) -> Option<String>;
    fn update_notice(&self, tag: &str) -> String;
    fn update_command(&self, tag: &str) -> String;
    fn upgrade(&mut self, tag: &str) -> i32;
    /// The update runs after this process exits (Windows zip install).
    fn update_hands_off(&self) -> bool;

    // State
    fn settings(&self) -> &Settings;
    /// The login token in use (ANIWORLD_TOKEN or the saved one).
    fn token(&self) -> Option<String>;
    /// Write the Anime4K files and return their directory.
    fn install_anime4k(&mut self) -> io::Result<PathBuf>;
}

/// Top-level flow; the process exit code (Python `cli.run` plus the error
/// mapping of `__main__.main`: Blocked, Captcha, Network -> messages and 1).
pub fn run(args: &Args, deps: &mut dyn Deps) -> i32 {
    let _ = (args, deps);
    todo!("port cli.run")
}

/// `--episode S-E` -> (season, number); `0-N` is film N.
pub fn parse_episode_arg(value: &str) -> Option<(u32, u32)> {
    let _ = value;
    todo!()
}
