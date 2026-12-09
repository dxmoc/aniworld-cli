//! The production `Deps`: the live site, the real terminal, mpv, the browser.

use std::io;
use std::path::PathBuf;

use crate::args::Args;
use crate::cli::Deps;
use crate::config::{Settings, env_var};
use crate::http::{Client, Error};
use crate::models::{Episode, Hoster, Series, Stream};
use crate::player::PlayerNotFound;
use crate::site::Site;
use crate::term::{Abort, Kind};

pub struct RealDeps {
    pub site: Site,
    pub settings: Settings,
    pub token: Option<String>,
    pub player: Option<String>,
}

impl RealDeps {
    /// Settings from the environment and `args`, the client with the login token.
    pub fn new(args: &Args) -> RealDeps {
        let settings = Settings::from_env(args.lang.as_deref(), args.hoster.as_deref());
        let token = crate::auth::load_token(env_var("ANIWORLD_TOKEN").as_deref(), &settings.state_dir);
        let site = Site::new(Client::new(&settings.base_url, &settings.user_agent, token.as_deref()));
        RealDeps { site, settings, token, player: args.player.clone() }
    }
}

/// Whether a browser can show a window: always off Linux; on Linux only with
/// DISPLAY or WAYLAND_DISPLAY, else `webbrowser` would start a console browser
/// (lynx, w3m) inside the terminal. `env` treats empty as unset.
pub fn has_display_for(linux: bool, env: &dyn Fn(&str) -> Option<String>) -> bool {
    !linux || env("DISPLAY").is_some() || env("WAYLAND_DISPLAY").is_some()
}

impl Deps for RealDeps {
    fn search(&mut self, query: &str) -> Result<Vec<Series>, Error> {
        self.site.search(query)
    }
    fn list_seasons(&mut self, series: &Series) -> Result<Vec<u32>, Error> {
        self.site.list_seasons(series)
    }
    fn list_episodes(&mut self, series: &Series, season: u32) -> Result<Vec<Episode>, Error> {
        self.site.list_episodes(series, season)
    }
    fn list_hosters(&mut self, episode: &Episode) -> Result<Vec<Hoster>, Error> {
        self.site.list_hosters(episode)
    }
    fn resolve_stream(&mut self, hosters: &[Hoster], language: Option<&str>) -> Result<Option<Stream>, Error> {
        let mut report = |line: &str| crate::term::print_line(Kind::Info, line);
        let found = crate::resolve::resolve_stream(
            &self.site.client,
            hosters,
            language,
            &self.settings.prefs,
            &mut report,
            true,
        )?;
        Ok(found.map(|(stream, _)| stream))
    }
    fn line(&mut self, kind: Kind, text: &str) {
        crate::term::print_line(kind, text)
    }
    fn raw(&mut self, text: &str) {
        crate::term::raw(text)
    }
    fn stdout_tty(&self) -> bool {
        crate::term::stdout_is_tty()
    }
    fn stdin_tty(&self) -> bool {
        crate::term::stdin_is_tty()
    }
    fn terminal_width(&self) -> usize {
        crate::term::terminal_width()
    }
    fn select(&mut self, message: &str, labels: &[String], header: &str) -> Option<usize> {
        crate::term::select(&crate::term::find_fzf()?, message, labels, header)
    }
    fn fzf_available(&self) -> bool {
        crate::term::find_fzf().is_some()
    }
    fn read_line(&mut self, prompt: &str, abort: Abort) -> Option<String> {
        crate::term::read_line(prompt, abort)
    }
    fn find_player(&self) -> bool {
        crate::player::find_mpv(self.player.as_deref()).is_some()
    }
    fn play(&mut self, stream: &Stream, title: &str, extra: &[String]) -> Result<i32, PlayerNotFound> {
        crate::player::play(stream, self.player.as_deref(), Some(title), extra)
    }
    fn has_display(&self) -> bool {
        has_display_for(cfg!(target_os = "linux"), &env_var)
    }
    fn open_browser(&mut self, url: &str) -> bool {
        webbrowser::open(url).is_ok()
    }
    fn newer_release(&mut self) -> Option<String> {
        crate::update::newer_release(crate::VERSION, &self.settings.state_dir)
    }
    fn update_notice(&self, tag: &str) -> String {
        crate::update::notice(tag, crate::VERSION)
    }
    fn update_command(&self, tag: &str) -> String {
        crate::update::command(tag)
    }
    fn upgrade(&mut self, tag: &str) -> i32 {
        crate::update::upgrade(tag)
    }
    fn can_upgrade(&self) -> bool {
        crate::update::can_upgrade()
    }
    fn update_hands_off(&self) -> bool {
        crate::update::hands_off()
    }
    fn settings(&self) -> &Settings {
        &self.settings
    }
    fn token(&self) -> Option<String> {
        self.token.clone()
    }
    fn install_anime4k(&mut self) -> Result<PathBuf, (PathBuf, io::Error)> {
        let dir = crate::anime4k::default_dir();
        match crate::anime4k::install(&dir) {
            Ok(()) => Ok(dir),
            Err(e) => Err((dir, e)),
        }
    }
}
