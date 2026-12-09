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
use crate::state::{Entry, Store};
use crate::term::{Abort, Kind};
use crate::{anime4k, auth, i18n, player, resolve, t, term};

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
    /// Write the Anime4K files and return their directory; on failure the
    /// directory too, since the warning names it.
    fn install_anime4k(&mut self) -> Result<PathBuf, (PathBuf, io::Error)>;
}

/// A navigation position: the episodes of the chosen season and the index of
/// the current one (the season itself, as in Python's `Nav`, first).
type Nav = (u32, Vec<Episode>, usize);

/// Top-level flow; the process exit code (Python `cli.run` plus the error
/// mapping of `__main__.main`: Blocked, Captcha, Network -> messages and 1).
pub fn run(args: &Args, deps: &mut dyn Deps) -> i32 {
    let mut flow = Flow { args, deps, errors: Vec::new() };
    let e = match flow.run() {
        Ok(code) => return code,
        Err(e) => e,
    };
    match &e {
        Error::Blocked { status, protection, .. } => {
            flow.error(t!("blocked", status, protection));
            if e.is_cloudflare() {
                flow.error(t!("cloudflare_block"));
            }
        }
        Error::Captcha { .. } => {
            flow.error(t!("captcha_required"));
            flow.login_hint(true);
        }
        Error::Network(_) => {
            flow.error(t!("network_error"));
            // Python re-raised here for the traceback; the detail is what it showed.
            if args.debug {
                flow.error(e.to_string());
            }
        }
    }
    1
}

/// `--episode S-E` -> (season, number); `0-N` is film N.
pub fn parse_episode_arg(value: &str) -> Option<(u32, u32)> {
    let (season, number) = value.split_once('-')?;
    if number.contains('-') {
        return None;
    }
    Some((season.trim().parse().ok()?, number.trim().parse().ok()?))
}

/// fzf menu like ani-cli: no choices give None, a lone choice is taken without fzf.
pub fn select(deps: &mut dyn Deps, message: &str, labels: &[String], header: &str) -> Option<usize> {
    match labels.len() {
        0 => None,
        1 => Some(0),
        _ => deps.select(message, labels, header),
    }
}

/// Error lines wrapped to the terminal width, since fzf cuts long header lines.
pub fn menu_header(messages: &[String], columns: usize) -> String {
    let width = columns.saturating_sub(2).max(20);
    messages.iter().flat_map(|m| wrap(m, width)).collect::<Vec<_>>().join("\n")
}

/// Python `textwrap.wrap(text, width, break_long_words=False, break_on_hyphens=False)`.
/// shortcut: a tab counts as one column (textwrap expands it to 8); error lines carry no tabs.
fn wrap(text: &str, width: usize) -> Vec<String> {
    // Runs of whitespace and of other characters, whitespace turned into spaces.
    let mut chunks: Vec<String> = Vec::new();
    for c in text.chars() {
        let space = matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | ' ');
        let c = if space { ' ' } else { c };
        match chunks.last_mut() {
            Some(last) if last.starts_with(' ') == space => last.push(c),
            _ => chunks.push(c.to_string()),
        }
    }
    chunks.reverse();
    let len = |s: &String| s.chars().count();
    let mut lines = Vec::new();
    while !chunks.is_empty() {
        let mut line: Vec<String> = Vec::new();
        let mut used = 0;
        // Leading whitespace is dropped on every line but the first.
        if !lines.is_empty() && chunks.last().is_some_and(|c| c.starts_with(' ')) {
            chunks.pop();
        }
        while let Some(chunk) = chunks.last() {
            if used + len(chunk) > width {
                break;
            }
            used += len(chunk);
            line.extend(chunks.pop());
        }
        // A word longer than the width goes on a line of its own, unbroken.
        if line.is_empty() && chunks.last().is_some_and(|c| len(c) > width) {
            line.extend(chunks.pop());
        }
        if line.last().is_some_and(|c| c.starts_with(' ')) {
            line.pop();
        }
        if !line.is_empty() {
            lines.push(line.concat());
        }
    }
    lines
}

/// Python's `repr` of a str dict, for the `--debug` headers line.
/// shortcut: escapes only ASCII control characters, not other non-printables; header values are ASCII.
fn headers_repr(headers: &[(String, String)]) -> String {
    fn repr(s: &str) -> String {
        let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
        let mut out = String::from(quote);
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if c == quote => {
                    out.push('\\');
                    out.push(c);
                }
                c if c.is_ascii_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push(quote);
        out
    }
    let items: Vec<String> = headers.iter().map(|(k, v)| format!("{}: {}", repr(k), repr(v))).collect();
    format!("{{{}}}", items.join(", "))
}

fn season_label(season: u32) -> String {
    if season == 0 { t!("movies_label") } else { t!("season_label", season) }
}

/// Menu text for an episode: just its number (plus title), like ani-cli.
fn episode_label(episode: &Episode) -> String {
    if episode.title.is_empty() { episode.number.to_string() } else { format!("{} {}", episode.number, episode.title) }
}

/// "episode 2" for the playing lines, as in ani-cli; movies keep "Film N".
fn playing_label(episode: &Episode) -> String {
    if episode.season == 0 { episode.label() } else { t!("episode_label", episode.number) }
}

/// Readable label for a language token, the raw token if there is none.
fn lang_label(token: &str) -> String {
    i18n::lookup(&format!("lang_{token}")).map_or_else(|| token.to_string(), String::from)
}

struct Flow<'a> {
    args: &'a Args,
    deps: &'a mut dyn Deps,
    /// Error lines since the playback loop last cleared it. The fzf menu after
    /// a failed episode covers the terminal, so it repeats them as its header.
    errors: Vec<String>,
}

impl Flow<'_> {
    fn info(&mut self, text: &str) {
        self.deps.line(Kind::Info, text);
    }

    fn warn(&mut self, text: &str) {
        self.deps.line(Kind::Warn, text);
    }

    fn error(&mut self, text: String) {
        self.deps.line(Kind::Error, &text);
        self.errors.push(text);
    }

    fn select(&mut self, message: &str, labels: &[String], header: &str) -> Option<usize> {
        select(self.deps, message, labels, header)
    }

    fn store(&self) -> Store {
        Store::new(self.deps.settings().state_dir.clone())
    }

    fn run(&mut self) -> Result<i32, Error> {
        // Scripts and pipes do not need the update hint.
        if self.deps.stdout_tty()
            && let Some(tag) = self.deps.newer_release()
        {
            if self.deps.stdin_tty() && !self.args.no_menu {
                if self.offer_update(&tag) {
                    return Ok(0);
                }
            } else {
                let notice = self.deps.update_notice(&tag);
                self.warn(&notice);
            }
        }

        // mpv is required for actual playback (not for --debug).
        if !self.args.debug && !self.deps.find_player() {
            self.error(t!("mpv_missing"));
            self.error(player::install_hint());
            return Ok(1);
        }
        // fzf draws every menu.
        if !self.args.no_menu && !self.deps.fzf_available() {
            self.error(t!("fzf_missing"));
            return Ok(1);
        }

        // Without menus nothing can be aborted, so a missing series/episode is an error.
        let failed = i32::from(self.args.no_menu);
        let series = if self.args.watchlist { self.pick_from_watchlist() } else { self.search_and_pick()? };
        let Some(series) = series else { return Ok(failed) };
        let Some(nav) = self.initial_nav(&series)? else { return Ok(failed) };
        self.playback_loop(&series, nav)
    }

    /// Ask to update now (Enter = yes). True when aniworld-cli should quit.
    fn offer_update(&mut self, tag: &str) -> bool {
        let version = tag.trim_start_matches('v');
        let prompt = term::styled(&t!("update_prompt", version, crate::VERSION), "1;33", self.deps.stdout_tty());
        // Ctrl+C quits here as everywhere else.
        let Some(answer) = self.deps.read_line(&prompt, Abort { message: None, code: 0 }) else {
            self.deps.raw("\n");
            return true;
        };
        if !matches!(answer.trim().to_lowercase().as_str(), "" | "y" | "yes") {
            return false;
        }
        if self.deps.upgrade(tag) != 0 {
            let command = self.deps.update_command(tag);
            self.error(t!("update_failed", command));
            return false; // still usable on the old version
        }
        let done = if self.deps.update_hands_off() { t!("update_handed_off") } else { t!("update_done", version) };
        self.info(&done);
        true
    }

    fn resolve_query(&mut self) -> Option<String> {
        let mut query = self.args.query.clone().unwrap_or_default();
        if query.is_empty() && !self.args.no_menu {
            // Same prompt as ani-cli: bold cyan, asked again until something is typed.
            let prompt = term::styled(&format!("{} ", t!("search_prompt")), "1;36", self.deps.stdout_tty());
            let abort = Abort { message: Some((Kind::Error, t!("aborted"))), code: 0 };
            while query.trim().is_empty() {
                match self.deps.read_line(&prompt, abort.clone()) {
                    Some(line) => query = line,
                    None => {
                        self.deps.raw("\n");
                        return None;
                    }
                }
            }
        }
        let query = query.trim();
        (!query.is_empty()).then(|| query.to_string())
    }

    /// Resolve a query, search the site, and let the user pick a series.
    fn search_and_pick(&mut self) -> Result<Option<Series>, Error> {
        let Some(query) = self.resolve_query() else {
            self.error(t!(if self.args.no_menu { "no_query" } else { "aborted" }));
            return Ok(None);
        };
        self.info(&t!("searching"));
        let results = self.deps.search(&query)?;
        if results.is_empty() {
            self.error(t!("no_results", query));
            return Ok(None);
        }
        let series = if self.args.no_menu {
            results.into_iter().next()
        } else {
            let labels: Vec<String> =
                results.iter().enumerate().map(|(i, s)| format!("{} {}", i + 1, s.title)).collect();
            self.select(&t!("choose_series"), &labels, "").and_then(|i| results.into_iter().nth(i))
        };
        if series.is_none() {
            self.error(t!("aborted"));
        }
        Ok(series)
    }

    /// Pick a series from the watched-history store, skipping search entirely.
    fn pick_from_watchlist(&mut self) -> Option<Series> {
        let entries = self.store().list_entries();
        if entries.is_empty() {
            self.error(t!("watchlist_empty"));
            return None;
        }
        // Rebuild the URL from the slug: stored ones may predate a site redesign
        // or a different ANIWORLD_BASE_URL.
        let base = &self.deps.settings().base_url;
        let series: Vec<Series> = entries
            .iter()
            .map(|e| Series {
                title: e.title.clone().unwrap_or_else(|| e.slug.clone()),
                slug: e.slug.clone(),
                url: format!("{base}/anime/{}", e.slug),
            })
            .collect();
        if self.args.no_menu {
            return series.into_iter().next();
        }
        let labels: Vec<String> = entries
            .iter()
            .zip(&series)
            .enumerate()
            .map(|(i, (e, s))| {
                format!("{} {}", i + 1, t!("watchlist_entry", s.title, e.label.as_deref().unwrap_or("?")))
            })
            .collect();
        self.select(&t!("choose_from_watchlist"), &labels, "").and_then(|i| series.into_iter().nth(i))
    }

    /// Decide the first episode: from --episode, from --no-menu defaults, or menu.
    fn initial_nav(&mut self, series: &Series) -> Result<Option<Nav>, Error> {
        if let Some(value) = self.args.episode.as_deref().filter(|v| !v.is_empty()) {
            let Some((season, number)) = parse_episode_arg(value) else {
                self.error(t!("episode_arg_invalid", value));
                return Ok(None);
            };
            if !self.deps.list_seasons(series)?.contains(&season) {
                self.error(t!("season_not_found", season));
                return Ok(None);
            }
            let episodes = self.deps.list_episodes(series, season)?;
            if let Some(index) = episodes.iter().position(|e| e.number == number) {
                return Ok(Some((season, episodes, index)));
            }
            self.error(t!("episode_not_found", number));
            return Ok(None);
        }

        let progress = self.store().get_progress(&series.slug);
        if self.args.no_menu {
            // -w --no-menu continues the most recent series instead of restarting it.
            if self.args.watchlist
                && let Some(progress) = &progress
                && let Some(resumed) = self.nav_after_progress(series, progress)?
            {
                return Ok(Some(resumed));
            }
            let seasons = self.deps.list_seasons(series)?;
            // Prefer the first real season over the films section when available.
            let Some(season) = seasons.iter().copied().find(|&s| s != 0).or(seasons.first().copied()) else {
                self.error(t!("no_episodes"));
                return Ok(None);
            };
            let episodes = self.deps.list_episodes(series, season)?;
            if episodes.is_empty() {
                self.error(t!("no_episodes"));
                return Ok(None);
            }
            return Ok(Some((season, episodes, 0)));
        }

        // Interactive: offer to continue after the episode watched last.
        let resumed = match &progress {
            Some(progress) => self.nav_after_progress(series, progress)?,
            None => None,
        };
        if let Some(resumed) = resumed {
            let labels = [t!("resume_continue", resumed.1[resumed.2].label()), t!("resume_choose_other")];
            match self.select(&t!("resume_prompt"), &labels, "") {
                None => return Ok(None), // aborted (Esc / Ctrl-C)
                Some(0) => return Ok(Some(resumed)),
                Some(_) => {}
            }
        }
        self.choose_episode_nav(series)
    }

    /// Position of the episode after the stored one, like ani-cli's history.
    /// At the end of a season this is the next season's first episode; after
    /// the very last episode it stays on that episode. None if it is gone.
    fn nav_after_progress(&mut self, series: &Series, progress: &Entry) -> Result<Option<Nav>, Error> {
        let (Some(season), Some(number)) = (progress.season, progress.number) else { return Ok(None) };
        self.info(&t!("loading_series"));
        let episodes = self.deps.list_episodes(series, season)?;
        let Some(index) = episodes.iter().position(|e| e.number == number) else { return Ok(None) };
        if index + 1 < episodes.len() {
            return Ok(Some((season, episodes, index + 1)));
        }
        // Films (season 0) do not continue into season 1.
        if season != 0
            && let Some(later) = self.deps.list_seasons(series)?.into_iter().find(|&s| s > season)
        {
            let next = self.deps.list_episodes(series, later)?;
            if !next.is_empty() {
                return Ok(Some((later, next, 0)));
            }
        }
        Ok(Some((season, episodes, index)))
    }

    /// Interactive season -> episode selection.
    fn choose_episode_nav(&mut self, series: &Series) -> Result<Option<Nav>, Error> {
        self.info(&t!("loading_series"));
        let seasons = self.deps.list_seasons(series)?;
        if seasons.is_empty() {
            self.error(t!("no_episodes"));
            return Ok(None);
        }
        let labels: Vec<String> = seasons.iter().map(|&s| season_label(s)).collect();
        let Some(picked) = self.select(&t!("choose_season"), &labels, "") else { return Ok(None) };
        let season = seasons[picked];

        let episodes = self.deps.list_episodes(series, season)?;
        if episodes.is_empty() {
            self.error(t!("no_episodes"));
            return Ok(None);
        }
        let labels: Vec<String> = episodes.iter().map(episode_label).collect();
        Ok(self.select(&t!("choose_episode"), &labels, "").map(|index| (season, episodes, index)))
    }

    /// Play the current episode, then offer the ani-cli style menu until the user exits.
    fn playback_loop(&mut self, series: &Series, nav: Nav) -> Result<i32, Error> {
        let (_, mut episodes, mut index) = nav;
        let mut preferred: Option<String> = None;
        loop {
            let episode = episodes[index].clone();
            // Like ani-cli: status lines of a successful run are wiped after playback.
            let tty = self.deps.stdout_tty();
            if tty {
                self.deps.raw("\x1b7");
            }
            self.info(&t!("now_playing", playing_label(&episode)));
            self.errors.clear();
            let (rc, language) = self.resolve_and_play(&episode, preferred.take(), series)?;
            preferred = language;
            if tty && rc == 0 && !self.args.debug {
                self.deps.raw("\x1b8\x1b[J");
            }
            // Remember this as the resume point, but only if it actually played.
            if rc == 0 && !self.args.debug {
                self.store().record(series, &episode);
            }
            // --debug resolves one episode and stops.
            if self.args.debug {
                return Ok(rc);
            }
            // Auto mode advances until the season ends; a failed episode stops
            // it rather than burning through the season.
            if self.args.auto {
                if rc != 0 {
                    return Ok(rc);
                }
                if index + 1 < episodes.len() {
                    index += 1;
                    self.info(&t!("auto_next"));
                    continue;
                }
                self.info(&t!("auto_season_end"));
                return Ok(rc);
            }
            // --no-menu plays exactly one episode.
            if self.args.no_menu {
                return Ok(rc);
            }

            let header = if rc != 0 { menu_header(&self.errors, self.deps.terminal_width()) } else { String::new() };
            match self.post_playback_menu(series, &episode, index + 1 < episodes.len(), index > 0, &header) {
                None | Some("quit") => {
                    self.info(&t!("goodbye"));
                    return Ok(0);
                }
                Some("next") => index += 1,
                Some("previous") => index -= 1,
                Some("other") => match self.choose_episode_nav(series)? {
                    Some((_, other, picked)) => (episodes, index) = (other, picked),
                    None => {
                        self.info(&t!("goodbye"));
                        return Ok(0);
                    }
                },
                Some(_) => {} // replay
            }
        }
    }

    /// Shown after mpv exits, laid out like ani-cli's next/replay/previous menu.
    /// "next"/"previous" are left out at the ends of the season, so picking
    /// them can never fall back to replaying the current episode.
    fn post_playback_menu(
        &mut self,
        series: &Series,
        episode: &Episode,
        has_next: bool,
        has_previous: bool,
        header: &str,
    ) -> Option<&'static str> {
        let mut choices = Vec::new();
        if has_next {
            choices.push(("next_episode", "next"));
        }
        choices.push(("replay_episode", "replay"));
        if has_previous {
            choices.push(("previous_episode", "previous"));
        }
        choices.extend([("other_episode", "other"), ("quit", "quit")]);
        let labels: Vec<String> = choices.iter().map(|(key, _)| t!(key)).collect();
        let message = t!("what_next", playing_label(episode), series.title);
        self.select(&message, &labels, header).map(|i| choices[i].1)
    }

    /// Decide the language for this episode: a concrete token, or None for
    /// "by priority". The menu shows only interactively with more than one
    /// language on offer; --lang and --no-menu skip it. A previously chosen
    /// language is reused while it is still on offer.
    fn choose_language(&mut self, hosters: &[Hoster], remembered: Option<&str>) -> Option<String> {
        if self.args.no_menu || self.args.lang.as_deref().is_some_and(|l| !l.is_empty()) {
            return None;
        }
        let languages = resolve::available_languages(hosters, &self.deps.settings().prefs);
        if let Some(remembered) = remembered.filter(|r| languages.iter().any(|l| l == r)) {
            return Some(remembered.to_string());
        }
        if languages.len() <= 1 {
            return languages.into_iter().next();
        }
        let labels: Vec<String> = languages.iter().map(|l| lang_label(l)).collect();
        let picked = self.select(&t!("choose_language"), &labels, "").map(|i| languages[i].clone());
        // fzf's screen switch overwrote the cursor the playback loop saved. Wipe
        // the two status lines above ("Playing ...", "Loading hosters...") and save it again.
        if self.deps.stdout_tty() {
            self.deps.raw("\x1b[2A\x1b[J\x1b7");
        }
        picked
    }

    /// Load hosters, let the user pick a language, resolve and play (or print
    /// with --debug). The exit code and the language to carry to the next episode.
    fn resolve_and_play(
        &mut self,
        episode: &Episode,
        preferred: Option<String>,
        series: &Series,
    ) -> Result<(i32, Option<String>), Error> {
        self.info(&t!("loading_hosters"));
        let hosters = self.deps.list_hosters(episode)?;
        if hosters.is_empty() {
            self.open_in_browser(&episode.url, "no_hosters");
            return Ok((1, preferred));
        }
        let language = self.choose_language(&hosters, preferred.as_deref());
        // Remember a concrete pick; keep the old one when resolution is automatic.
        let next = language.clone().or(preferred);
        let stream = match self.deps.resolve_stream(&hosters, language.as_deref()) {
            Err(Error::Captcha { .. }) => {
                self.open_in_browser(&episode.url, "captcha");
                return Ok((1, next));
            }
            other => other?,
        };
        let Some(stream) = stream else {
            self.open_in_browser(&episode.url, "hosters");
            return Ok((1, next));
        };
        if self.args.debug {
            self.deps.line(Kind::Plain, &t!("debug_stream_url", stream.url));
            self.deps.line(Kind::Plain, &t!("debug_headers", headers_repr(&stream.headers)));
            return Ok((0, next));
        }
        let title = format!("{} – {}", series.title, episode.label());
        Ok((self.play_stream(&stream, &title), next))
    }

    /// Hand an unplayable episode to the default browser, or print its URL.
    /// `reason` picks the message: "captcha" (never automated: the user solves
    /// it and watches there), "hosters" (none returned a playable stream) or
    /// "no_hosters" (none matched at all).
    fn open_in_browser(&mut self, url: &str, reason: &str) {
        let opened = self.deps.has_display() && self.deps.open_browser(url);
        self.error(t!(&format!("{reason}_browser_{}", if opened { "opened" } else { "url" }), url));
        self.login_hint(reason == "captcha");
    }

    /// Point at --login, or say the token expired when a token did not help.
    fn login_hint(&mut self, captcha: bool) {
        match self.deps.token() {
            None => self.error(t!("login_hint")),
            Some(token) if captcha => self.error(t!("token_expired", auth::mask_token(&token))),
            Some(_) => {}
        }
    }

    /// Launch mpv, surfacing an error if it cannot start.
    fn play_stream(&mut self, stream: &Stream, title: &str) -> i32 {
        self.info(&t!("starting_player"));
        let state_file = self.deps.settings().state_dir.join("anime4k");
        let active = anime4k::start_preset(self.args.anime4k.as_deref(), &state_file);
        let mut extra = match self.deps.install_anime4k() {
            Ok(dir) => anime4k::mpv_args(&dir, &active, &state_file),
            Err((dir, e)) => {
                if active != "off" {
                    self.warn(&t!("shaders_missing", dir.display(), e));
                }
                Vec::new()
            }
        };
        // After the shaders, so mpv's last-wins rule leaves the final say here.
        extra.extend(player::split_args(self.args.mpv_args.as_deref(), !cfg!(windows)));
        match self.deps.play(stream, title, &extra) {
            Err(PlayerNotFound(hint)) => {
                self.error(t!("mpv_missing"));
                self.error(hint);
                1
            }
            Ok(rc) => {
                // mpv no longer prints to the terminal, so say when it failed (0 = quit or end).
                if rc != 0 {
                    self.error(t!("player_failed", rc));
                }
                rc
            }
        }
    }
}
