//! The interactive flow (`cli::run`) against a scripted fake `Deps`: no network,
//! no fzf, no mpv, no browser. Ports of the Python flow tests (m6, m10, m11,
//! m15, m16, m17) plus the flows Python only tested by hand.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::PathBuf;

use aniworld_cli::args::Args;
use aniworld_cli::cli::{self, Deps, parse_episode_arg};
use aniworld_cli::config::{Prefs, Settings};
use aniworld_cli::http::Error;
use aniworld_cli::models::{Episode, Hoster, Series, Stream};
use aniworld_cli::player::PlayerNotFound;
use aniworld_cli::real::has_display_for;
use aniworld_cli::state::Store;
use aniworld_cli::term::{Abort, Kind};
use aniworld_cli::{VERSION, anime4k};

const TOKEN: &str = "s3cr3t-remember-token-value";

#[derive(Debug, Clone, PartialEq)]
enum Out {
    Line(Kind, String),
    Raw(String),
}

#[derive(Debug)]
struct Menu {
    message: String,
    labels: Vec<String>,
    header: String,
}

struct Fake {
    tmp: tempfile::TempDir,
    settings: Settings,
    token: Option<String>,
    // site
    results: Vec<Series>,
    search_error: Option<Error>,
    /// season -> episode count, the same for every series
    seasons: BTreeMap<u32, u32>,
    hosters: Vec<Hoster>,
    /// Answers of `resolve_stream` in order; a playable stream once empty.
    resolves: VecDeque<Result<Option<Stream>, Error>>,
    stream: Stream,
    searches: Vec<String>,
    listed: Vec<Series>,
    resolved_langs: Vec<Option<String>>,
    // terminal
    out: Vec<Out>,
    stdout_tty: bool,
    stdin_tty: bool,
    width: usize,
    fzf: bool,
    /// fzf picks in order: the first label starting with the text, None = Esc.
    picks: VecDeque<Option<&'static str>>,
    menus: Vec<Menu>,
    /// Typed lines in order; None (or none left) = EOF.
    answers: VecDeque<Option<&'static str>>,
    prompts: Vec<(String, Abort)>,
    // player and browser
    mpv: bool,
    play_rcs: VecDeque<i32>,
    plays: Vec<(String, Vec<String>)>,
    state_dir_at_play: Vec<bool>,
    display: bool,
    browser_ok: bool,
    opened: Vec<String>,
    // update
    newer: Option<String>,
    upgrade_rc: i32,
    upgrades: Vec<String>,
    hands_off: bool,
    can_upgrade: bool,
    anime4k_fails: bool,
}

fn series(title: &str, slug: &str) -> Series {
    Series { title: title.into(), slug: slug.into(), url: format!("https://aniworld.to/anime/{slug}") }
}

fn episode_url(slug: &str, season: u32, number: u32) -> String {
    format!("https://aniworld.to/anime/stream/{slug}/staffel-{season}/episode-{number}")
}

fn hoster(lang: &str) -> Hoster {
    Hoster { name: "VOE".into(), lang_key: 1, lang: lang.into(), redirect_url: "https://aniworld.to/r?t=1".into() }
}

impl Fake {
    fn new() -> Fake {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings {
            base_url: "https://aniworld.to".into(),
            user_agent: "ua".into(),
            prefs: Prefs::default(),
            state_dir: tmp.path().join("state"),
        };
        Fake {
            tmp,
            settings,
            token: None,
            results: vec![series("Naruto", "naruto")],
            search_error: None,
            seasons: BTreeMap::from([(1, 3)]),
            hosters: vec![hoster("ger-dub")],
            resolves: VecDeque::new(),
            stream: Stream {
                url: "https://cdn/x.m3u8".into(),
                headers: vec![("Referer".into(), "https://x/".into()), ("User-Agent".into(), "ua".into())],
            },
            searches: Vec::new(),
            listed: Vec::new(),
            resolved_langs: Vec::new(),
            out: Vec::new(),
            stdout_tty: false,
            stdin_tty: false,
            width: 80,
            fzf: true,
            picks: VecDeque::new(),
            menus: Vec::new(),
            answers: VecDeque::new(),
            prompts: Vec::new(),
            mpv: true,
            play_rcs: VecDeque::new(),
            plays: Vec::new(),
            state_dir_at_play: Vec::new(),
            display: true,
            browser_ok: true,
            opened: Vec::new(),
            newer: None,
            upgrade_rc: 0,
            upgrades: Vec::new(),
            hands_off: false,
            can_upgrade: true,
            anime4k_fails: false,
        }
    }

    fn gated(mut self) -> Fake {
        self.resolves = (0..5).map(|_| Err(Error::Captcha { url: "https://aniworld.to/r?t=x".into() })).collect();
        self
    }

    fn all_failed(mut self) -> Fake {
        self.resolves = (0..5).map(|_| Ok(None)).collect();
        self
    }

    fn no_hosters(mut self) -> Fake {
        self.hosters.clear();
        self
    }

    fn picks(mut self, picks: &[Option<&'static str>]) -> Fake {
        self.picks = picks.iter().copied().collect();
        self
    }

    fn lines(&self, kind: Kind) -> Vec<&str> {
        self.out
            .iter()
            .filter_map(|o| match o {
                Out::Line(k, text) if *k == kind => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// stderr as the user would read it (error lines).
    fn err(&self) -> String {
        self.lines(Kind::Error).join("\n")
    }

    /// Everything written, lines and raw escapes.
    fn all(&self) -> String {
        self.out
            .iter()
            .map(|o| match o {
                Out::Line(_, text) => text.as_str(),
                Out::Raw(text) => text.as_str(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn played(&self) -> Vec<&str> {
        self.plays.iter().map(|(title, _)| title.as_str()).collect()
    }

    fn store(&self) -> Store {
        Store::new(self.settings.state_dir.clone())
    }

    fn anime4k_dir(&self) -> PathBuf {
        self.tmp.path().join("anime4k-files")
    }

    fn state_file(&self) -> PathBuf {
        self.settings.state_dir.join("anime4k")
    }

    fn remember(&self, series: &Series, season: u32, number: u32) {
        let ep = Episode { series_slug: series.slug.clone(), url: String::new(), season, number, title: String::new() };
        self.store().record(series, &ep);
    }
}

impl Deps for Fake {
    fn search(&mut self, query: &str) -> Result<Vec<Series>, Error> {
        self.searches.push(query.to_string());
        match &self.search_error {
            Some(e) => Err(e.clone()),
            None => Ok(self.results.clone()),
        }
    }
    fn list_seasons(&mut self, series: &Series) -> Result<Vec<u32>, Error> {
        self.listed.push(series.clone());
        Ok(self.seasons.keys().copied().collect())
    }
    fn list_episodes(&mut self, series: &Series, season: u32) -> Result<Vec<Episode>, Error> {
        self.listed.push(series.clone());
        let count = self.seasons.get(&season).copied().unwrap_or(0);
        Ok((1..=count)
            .map(|number| Episode {
                series_slug: series.slug.clone(),
                url: episode_url(&series.slug, season, number),
                season,
                number,
                title: String::new(),
            })
            .collect())
    }
    fn list_hosters(&mut self, _episode: &Episode) -> Result<Vec<Hoster>, Error> {
        Ok(self.hosters.clone())
    }
    fn resolve_stream(&mut self, _hosters: &[Hoster], language: Option<&str>) -> Result<Option<Stream>, Error> {
        self.resolved_langs.push(language.map(String::from));
        self.resolves.pop_front().unwrap_or_else(|| Ok(Some(self.stream.clone())))
    }
    fn line(&mut self, kind: Kind, text: &str) {
        self.out.push(Out::Line(kind, text.to_string()));
    }
    fn raw(&mut self, text: &str) {
        self.out.push(Out::Raw(text.to_string()));
    }
    fn stdout_tty(&self) -> bool {
        self.stdout_tty
    }
    fn stdin_tty(&self) -> bool {
        self.stdin_tty
    }
    fn terminal_width(&self) -> usize {
        self.width
    }
    fn select(&mut self, message: &str, labels: &[String], header: &str) -> Option<usize> {
        assert!(labels.len() >= 2, "fzf opened for {labels:?}");
        self.menus.push(Menu { message: message.into(), labels: labels.to_vec(), header: header.into() });
        let pick = self.picks.pop_front().unwrap_or_else(|| panic!("unexpected menu {message:?} {labels:?}"));
        pick.map(|p| labels.iter().position(|l| l.starts_with(p)).unwrap_or_else(|| panic!("no {p:?} in {labels:?}")))
    }
    fn fzf_available(&self) -> bool {
        self.fzf
    }
    fn read_line(&mut self, prompt: &str, abort: Abort) -> Option<String> {
        self.prompts.push((prompt.to_string(), abort));
        self.answers.pop_front().flatten().map(String::from)
    }
    fn find_player(&self) -> bool {
        self.mpv
    }
    fn play(&mut self, _stream: &Stream, title: &str, extra: &[String]) -> Result<i32, PlayerNotFound> {
        self.plays.push((title.to_string(), extra.to_vec()));
        self.state_dir_at_play.push(self.settings.state_dir.is_dir());
        Ok(self.play_rcs.pop_front().unwrap_or(0))
    }
    fn has_display(&self) -> bool {
        self.display
    }
    fn open_browser(&mut self, url: &str) -> bool {
        self.opened.push(url.to_string());
        self.browser_ok
    }
    fn newer_release(&mut self) -> Option<String> {
        self.newer.clone()
    }
    fn update_notice(&self, tag: &str) -> String {
        aniworld_cli::t!("update_available", tag.trim_start_matches('v'), VERSION, "the-update-command")
    }
    fn update_command(&self, _tag: &str) -> String {
        "the-update-command".into()
    }
    fn upgrade(&mut self, tag: &str) -> i32 {
        self.upgrades.push(tag.to_string());
        self.upgrade_rc
    }
    fn update_hands_off(&self) -> bool {
        self.hands_off
    }
    fn can_upgrade(&self) -> bool {
        self.can_upgrade
    }
    fn settings(&self) -> &Settings {
        &self.settings
    }
    fn token(&self) -> Option<String> {
        self.token.clone()
    }
    fn install_anime4k(&mut self) -> Result<PathBuf, (PathBuf, io::Error)> {
        let dir = self.anime4k_dir();
        if self.anime4k_fails { Err((dir, io::Error::other("disk full"))) } else { Ok(dir) }
    }
}

fn args() -> Args {
    Args { query: Some("naruto".into()), ..Default::default() }
}

fn no_menu() -> Args {
    Args { no_menu: true, ..args() }
}

fn episode(value: &str) -> Args {
    Args { episode: Some(value.into()), ..args() }
}

// --- m6: --episode --------------------------------------------------------

#[test]
fn parse_episode_arg_valid() {
    assert_eq!(parse_episode_arg("1-3"), Some((1, 3)));
    assert_eq!(parse_episode_arg("0-1"), Some((0, 1))); // films
    assert_eq!(parse_episode_arg("12-345"), Some((12, 345)));
}

#[test]
fn parse_episode_arg_invalid() {
    assert_eq!(parse_episode_arg("1"), None);
    assert_eq!(parse_episode_arg("a-b"), None);
    assert_eq!(parse_episode_arg("1-2-3"), None);
    assert_eq!(parse_episode_arg(""), None);
}

// --- m10: menus and the playback loop ---------------------------------------

#[test]
fn select_single_choice_skips_fzf() {
    let mut fake = Fake::new();
    assert_eq!(cli::select(&mut fake, "x", &["only".into()], ""), Some(0));
    assert_eq!(cli::select(&mut fake, "x", &[], ""), None);
    assert!(fake.menus.is_empty());
}

#[test]
fn post_playback_menu_hides_next_and_previous_at_season_ends() {
    let mut fake = Fake::new().picks(&[Some("quit")]);
    fake.seasons = BTreeMap::from([(1, 1)]);
    assert_eq!(cli::run(&args(), &mut fake), 0);
    assert_eq!(fake.menus[0].labels, ["replay", "select", "quit"]);

    let mut fake = Fake::new().picks(&[Some("quit")]);
    assert_eq!(cli::run(&episode("1-2"), &mut fake), 0);
    assert_eq!(fake.menus[0].labels, ["next", "replay", "previous", "select", "quit"]);
    assert_eq!(fake.menus[0].message, "Playing episode 2 of Naruto...");
}

#[test]
fn playback_loop_follows_menu_actions() {
    let mut fake = Fake::new().picks(&[Some("next"), Some("previous"), Some("replay"), Some("quit")]);
    assert_eq!(cli::run(&episode("1-1"), &mut fake), 0);
    assert_eq!(fake.played(), ["Naruto – S01E01", "Naruto – S01E02", "Naruto – S01E01", "Naruto – S01E01"]);
    assert_eq!(fake.lines(Kind::Info).last(), Some(&"See you, Space Cowboy..."));
}

#[test]
fn failed_playback_is_not_recorded() {
    let mut fake = Fake::new();
    fake.play_rcs = VecDeque::from([1]);
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert_eq!(fake.store().get_progress("naruto"), None);
    assert!(fake.err().contains("mpv stopped with an error (exit code 1)"));
}

#[test]
fn auto_mode_stops_on_failed_episode() {
    let mut fake = Fake::new();
    fake.play_rcs = VecDeque::from([0, 1, 0]);
    let args = Args { auto: true, ..episode("1-1") };
    assert_eq!(cli::run(&args, &mut fake), 1);
    assert_eq!(fake.played(), ["Naruto – S01E01", "Naruto – S01E02"]);
}

#[test]
fn no_menu_errors_exit_nonzero() {
    let mut fake = Fake::new();
    let args = Args { debug: true, no_menu: true, ..Default::default() };
    assert_eq!(cli::run(&args, &mut fake), 1);
    assert_eq!(fake.err(), "No search term given!");

    // An interactive abort is not an error.
    let mut fake = Fake::new();
    let args = Args { debug: true, ..Default::default() };
    assert_eq!(cli::run(&args, &mut fake), 0);
    assert_eq!(fake.err(), "Aborted.");
}

#[test]
fn playing_lines_say_episode_not_season_code() {
    let mut fake = Fake::new();
    fake.seasons = BTreeMap::from([(2, 3)]);
    cli::run(&Args { no_menu: true, ..episode("2-3") }, &mut fake);
    assert!(fake.lines(Kind::Info).contains(&"Playing episode 3..."));

    let mut fake = Fake::new();
    fake.seasons = BTreeMap::from([(0, 1), (1, 1)]);
    cli::run(&Args { no_menu: true, ..episode("0-1") }, &mut fake);
    assert!(fake.lines(Kind::Info).contains(&"Playing Film 1..."));
}

#[test]
fn resume_continues_after_last_watched() {
    let cases: [(&[_], _, _); 4] = [
        (&[(1, 3)], (1, 1), "S01E02"),         // next episode in the same season
        (&[(1, 3), (2, 2)], (1, 3), "S02E01"), // season finished -> next season
        (&[(0, 2), (1, 3)], (0, 2), "Film 2"), // last film does not jump into season 1
        (&[(1, 3)], (1, 3), "S01E03"),         // series finished -> stay on the last episode
    ];
    for (seasons, stored, expected) in cases {
        let mut fake = Fake::new().picks(&[Some("Continue"), Some("quit")]);
        fake.seasons = seasons.iter().copied().collect();
        fake.remember(&series("Naruto", "naruto"), stored.0, stored.1);
        assert_eq!(cli::run(&args(), &mut fake), 0);
        assert_eq!(fake.menus[0].message, "Resume?");
        assert_eq!(fake.menus[0].labels, [format!("Continue with {expected}"), "Select another episode".into()]);
        assert_eq!(fake.played(), [format!("Naruto – {expected}")], "stored {stored:?}");
    }
}

#[test]
fn resume_gone_episode_returns_none() {
    let mut fake = Fake::new().picks(&[Some("1"), Some("quit")]);
    fake.seasons = BTreeMap::from([(1, 2)]);
    fake.remember(&series("Naruto", "naruto"), 1, 9);
    assert_eq!(cli::run(&args(), &mut fake), 0);
    assert_eq!(fake.menus[0].message, "Select episode:");
}

#[test]
fn missing_fzf_stops_before_menus() {
    let mut fake = Fake::new();
    fake.fzf = false;
    assert_eq!(cli::run(&Args { debug: true, ..args() }, &mut fake), 1);
    assert!(fake.searches.is_empty());
    assert!(fake.err().starts_with("fzf not found!"));
}

#[test]
fn watchlist_rebuilds_series_url_from_slug() {
    let mut fake = Fake::new();
    let old = Series { url: "https://old.example/anime/stream/naruto".into(), ..series("Naruto", "naruto") };
    fake.remember(&old, 1, 1);
    let args = Args { watchlist: true, no_menu: true, ..Default::default() };
    assert_eq!(cli::run(&args, &mut fake), 0);
    assert_eq!(fake.listed[0].url, "https://aniworld.to/anime/naruto");
}

// --- m16: captcha and failed episodes go to the browser ----------------------

fn browser_args() -> Args {
    Args { no_menu: true, ..episode("1-2") }
}

#[test]
fn captcha_opens_episode_page_in_browser() {
    let mut fake = Fake::new().gated();
    assert_eq!(cli::run(&browser_args(), &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 2)]);
    assert!(fake.err().contains(&format!("Opened the episode in your browser: {}", episode_url("naruto", 1, 2))));
}

#[test]
fn headless_only_prints_url() {
    let mut fake = Fake::new().gated();
    fake.browser_ok = false;
    assert_eq!(cli::run(&browser_args(), &mut fake), 1);
    assert!(fake.err().contains(&format!("Watch the episode in a browser: {}", episode_url("naruto", 1, 2))));
    assert!(!fake.err().contains("Opened"));
}

#[test]
fn browser_error_falls_back_to_printing() {
    // webbrowser::open failing is RealDeps::open_browser returning false.
    let mut fake = Fake::new().gated();
    fake.browser_ok = false;
    cli::run(&browser_args(), &mut fake);
    assert!(fake.err().contains(&format!("Watch the episode in a browser: {}", episode_url("naruto", 1, 2))));
}

#[test]
fn auto_mode_opens_browser_once_and_stops() {
    let mut fake = Fake::new().gated();
    let args = Args { auto: true, ..episode("1-1") };
    assert_eq!(cli::run(&args, &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 1)]);
    assert_eq!(fake.store().get_progress("naruto"), None);
}

#[test]
fn linux_without_display_skips_browser() {
    let mut fake = Fake::new().gated();
    fake.display = false;
    cli::run(&browser_args(), &mut fake);
    assert!(fake.opened.is_empty());
    assert!(fake.err().contains(&format!("Watch the episode in a browser: {}", episode_url("naruto", 1, 2))));
    assert!(!has_display_for(true, &|_| None));
}

#[test]
fn linux_wayland_counts_as_display() {
    assert!(has_display_for(true, &|name| (name == "WAYLAND_DISPLAY").then(|| "wayland-0".into())));
    assert!(has_display_for(true, &|name| (name == "DISPLAY").then(|| ":0".into())));
    assert!(has_display_for(false, &|_| None));
}

#[test]
fn all_hosters_failed_opens_episode_page() {
    let mut fake = Fake::new().all_failed();
    assert_eq!(cli::run(&browser_args(), &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 2)]);
    let err = fake.err();
    assert!(err.contains("All hosters failed to return a playable stream."));
    assert!(err.contains(&format!("Opened the episode in your browser: {}", episode_url("naruto", 1, 2))));
    assert!(!err.contains("captcha"));
}

#[test]
fn all_hosters_failed_headless_only_prints_url() {
    let mut fake = Fake::new().all_failed();
    fake.display = false;
    assert_eq!(cli::run(&Args { episode: Some("1-1".into()), ..browser_args() }, &mut fake), 1);
    assert!(fake.opened.is_empty());
    assert!(fake.err().contains(&format!("Watch the episode in a browser: {}", episode_url("naruto", 1, 1))));
    assert!(!fake.err().contains("Opened"));
}

#[test]
fn all_hosters_failed_auto_mode_opens_once() {
    let mut fake = Fake::new().all_failed();
    assert_eq!(cli::run(&Args { auto: true, ..episode("1-1") }, &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 1)]);
    assert_eq!(fake.store().get_progress("naruto"), None);
}

#[test]
fn no_hosters_opens_episode_page() {
    let mut fake = Fake::new().no_hosters();
    assert_eq!(cli::run(&browser_args(), &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 2)]);
    let err = fake.err();
    assert!(err.contains("No matching hosters found!"));
    assert!(err.contains(&format!("Opened the episode in your browser: {}", episode_url("naruto", 1, 2))));
    assert!(!err.contains("captcha"));
}

#[test]
fn no_hosters_headless_only_prints_url() {
    let mut fake = Fake::new().no_hosters();
    fake.display = false;
    assert_eq!(cli::run(&Args { episode: Some("1-1".into()), ..browser_args() }, &mut fake), 1);
    assert!(fake.opened.is_empty());
    assert!(fake.err().contains(&format!("Watch the episode in a browser: {}", episode_url("naruto", 1, 1))));
    assert!(!fake.err().contains("Opened"));
}

#[test]
fn no_hosters_auto_mode_opens_once() {
    let mut fake = Fake::new().no_hosters();
    assert_eq!(cli::run(&Args { auto: true, ..episode("1-1") }, &mut fake), 1);
    assert_eq!(fake.opened, [episode_url("naruto", 1, 1)]);
    assert_eq!(fake.store().get_progress("naruto"), None);
}

#[test]
fn menu_header_shows_captcha_reason() {
    let mut fake = Fake::new().gated().picks(&[Some("next"), Some("quit")]);
    cli::run(&episode("1-1"), &mut fake);
    let header = fake.menus[0].header.replace('\n', " ");
    assert!(header.contains(&format!("Opened the episode in your browser: {}", episode_url("naruto", 1, 1))));
    assert!(header.contains("Cloudflare captcha"));
}

#[test]
fn menu_header_shows_hosters_reason() {
    let mut fake = Fake::new().all_failed().picks(&[Some("next"), Some("quit")]);
    cli::run(&episode("1-1"), &mut fake);
    assert!(fake.menus[0].header.replace('\n', " ").contains("All hosters failed to return a playable stream."));
}

#[test]
fn menu_header_shows_no_hosters_reason() {
    let mut fake = Fake::new().no_hosters().picks(&[Some("next"), Some("quit")]);
    cli::run(&episode("1-1"), &mut fake);
    let header = fake.menus[0].header.replace('\n', " ");
    assert!(header.contains("No matching hosters found!"));
    assert!(header.contains(&format!("Opened the episode in your browser: {}", episode_url("naruto", 1, 1))));
}

#[test]
fn menu_header_only_for_the_failed_episode() {
    // Episode 1 fails (no stream), episode 2 plays: only the first menu has a header.
    let mut fake = Fake::new().picks(&[Some("next"), Some("quit")]);
    fake.resolves = VecDeque::from([Ok(None)]);
    cli::run(&episode("1-1"), &mut fake);
    assert!(fake.menus[0].header.contains("All hosters failed"));
    assert_eq!(fake.menus[1].header, "");
}

#[test]
fn menu_header_wraps_to_terminal_width() {
    let url = "https://aniworld.to/anime/stream/some-very-long-series-name/staffel-1/episode-1";
    let header = cli::menu_header(&[format!("Watch the episode in a browser: {url}")], 40);
    assert_eq!(header.split('\n').collect::<Vec<_>>(), ["Watch the episode in a browser:", url]);
    // Narrow terminals still get 20 columns.
    assert_eq!(cli::menu_header(&["aaaa bbbb cccc dddd eeee".into()], 5), "aaaa bbbb cccc dddd\neeee");
    // A line that starts at a space drops it.
    assert_eq!(cli::menu_header(&[format!("{} bb", "a".repeat(20))], 22), format!("{}\nbb", "a".repeat(20)));
}

#[test]
fn failed_episode_keeps_its_lines_on_screen() {
    let mut fake = Fake::new().picks(&[Some("next"), Some("quit")]);
    fake.stdout_tty = true;
    fake.resolves = VecDeque::from([Ok(None)]);
    cli::run(&episode("1-1"), &mut fake);
    let raw: Vec<&Out> = fake.out.iter().filter(|o| matches!(o, Out::Raw(_))).collect();
    assert_eq!(raw, [&Out::Raw("\x1b7".into()), &Out::Raw("\x1b7".into()), &Out::Raw("\x1b8\x1b[J".into())]);
}

// --- m15: a bot-protection block is not "no results" ---------------------------

#[test]
fn cli_explains_the_block_instead_of_no_results() {
    let mut fake = Fake::new();
    fake.search_error =
        Some(Error::Blocked { url: "https://aniworld.to/suche".into(), status: 403, protection: "DDoS-Guard".into() });
    assert_eq!(cli::run(&Args { query: Some("frieren".into()), ..no_menu() }, &mut fake), 1);
    let err = fake.err();
    assert!(!err.contains("No results found"));
    assert!(err.contains("HTTP 403"));
    assert!(err.contains("DDoS-Guard"));
    assert!(err.contains("VPN"));
    assert!(!err.contains("flaresolverr"));
}

#[test]
fn cli_adds_the_flaresolverr_hint_for_cloudflare() {
    let mut fake = Fake::new();
    fake.search_error =
        Some(Error::Blocked { url: "https://aniworld.to/suche".into(), status: 503, protection: "Cloudflare".into() });
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert!(fake.err().contains("flaresolverr"));
}

// --- m11: the update question at startup ---------------------------------------

/// A newer release out, a terminal on both ends, the answer typed at the question.
fn startup(answer: Option<&'static str>) -> Fake {
    let mut fake = Fake::new();
    fake.newer = Some("v9.0.0".into());
    fake.stdout_tty = true;
    fake.stdin_tty = true;
    fake.results.clear(); // stop right after the search
    fake.answers = VecDeque::from([answer]);
    fake
}

#[test]
fn enter_updates_and_quits() {
    let mut fake = startup(Some(""));
    assert_eq!(cli::run(&Args { debug: true, ..args() }, &mut fake), 0);
    assert_eq!((fake.upgrades.len(), fake.searches.len()), (1, 0));
    assert!(fake.lines(Kind::Info).contains(&"Updated to 9.0.0. Start aniworld-cli again."));
    assert_eq!(
        fake.prompts[0].0,
        format!("\x1b[2K\r\x1b[1;33mUpdate available: 9.0.0 (installed {VERSION}). Update now? [Y/n] \x1b[0m")
    );
}

#[test]
fn update_hands_off_on_windows_zip() {
    let mut fake = startup(Some("yes"));
    fake.hands_off = true;
    assert_eq!(cli::run(&args(), &mut fake), 0);
    assert_eq!(fake.lines(Kind::Info).last(), Some(&aniworld_cli::t!("update_handed_off").as_str()));
}

#[test]
fn anything_but_yes_goes_on_without_updating() {
    for text in ["n", "no", "frieren"] {
        let mut fake = startup(Some(text));
        cli::run(&Args { debug: true, ..args() }, &mut fake);
        assert_eq!((fake.upgrades.len(), fake.searches.len()), (0, 1), "{text}");
    }
}

#[test]
fn failed_update_names_the_command_and_goes_on() {
    let mut fake = startup(Some("y"));
    fake.upgrade_rc = 1;
    cli::run(&Args { debug: true, ..args() }, &mut fake);
    assert_eq!(fake.searches.len(), 1);
    assert!(fake.err().contains("Update failed. Run it yourself: the-update-command"));
}

#[test]
fn ctrl_c_at_the_question_quits() {
    // Ctrl+C runs the Abort in the real terminal; EOF takes the same way here.
    let mut fake = startup(None);
    assert_eq!(cli::run(&Args { debug: true, ..args() }, &mut fake), 0);
    assert_eq!(fake.prompts[0].1, Abort { message: None, code: 0 });
    assert_eq!((fake.upgrades.len(), fake.searches.len()), (0, 0));
    assert_eq!(fake.out.last(), Some(&Out::Raw("\n".into())));
}

#[test]
fn no_menu_only_prints_the_hint() {
    let mut fake = startup(Some("asked"));
    cli::run(&Args { debug: true, ..no_menu() }, &mut fake);
    assert!(fake.prompts.is_empty());
    assert!(fake.upgrades.is_empty());
    assert!(fake.lines(Kind::Warn).iter().any(|l| l.contains("Run: the-update-command")));
}

#[test]
fn unpacked_release_archive_only_gets_the_hint() {
    let mut fake = startup(Some("asked"));
    fake.can_upgrade = false;
    cli::run(&Args { debug: true, ..args() }, &mut fake);
    assert!(fake.prompts.is_empty());
    assert!(fake.upgrades.is_empty());
    assert!(fake.lines(Kind::Warn).iter().any(|l| l.contains("Run: the-update-command")));
    assert_eq!(fake.searches.len(), 1);
}

#[test]
fn without_a_terminal_on_stdin_only_the_hint() {
    let mut fake = startup(Some("asked"));
    fake.stdin_tty = false;
    cli::run(&Args { debug: true, ..args() }, &mut fake);
    assert!(fake.prompts.is_empty());
    assert!(fake.upgrades.is_empty());
    assert!(fake.lines(Kind::Warn).iter().any(|l| l.starts_with("Update available: 9.0.0")));
}

// --- m16: Anime4K in the mpv argv -------------------------------------------------

fn switcher(fake: &Fake, active: &str) -> Vec<String> {
    let (dir, name) = (fake.anime4k_dir(), anime4k::SCRIPT_NAME);
    vec![
        format!("--scripts-append={}", dir.join(format!("{name}.lua")).display()),
        format!("--script-opts-append={name}-dir={}", dir.display()),
        format!("--script-opts-append={name}-state={}", fake.state_file().display()),
        format!("--script-opts-append={name}-active={active}"),
    ]
}

fn remember_preset(fake: &Fake, preset: &str) {
    std::fs::create_dir_all(&fake.settings.state_dir).unwrap();
    std::fs::write(fake.state_file(), format!("{preset}\n")).unwrap();
}

fn extra(fake: &Fake) -> &[String] {
    &fake.plays[0].1
}

#[test]
fn off_loads_only_the_switcher() {
    let mut fake = Fake::new();
    assert_eq!(cli::run(&no_menu(), &mut fake), 0);
    assert_eq!(extra(&fake), switcher(&fake, "off"));
}

#[test]
fn remembered_preset_starts_with_its_shaders() {
    let mut fake = Fake::new();
    remember_preset(&fake, "a-hq");
    assert_eq!(cli::run(&no_menu(), &mut fake), 0);
    let mut expected = vec![format!("--glsl-shaders={}", anime4k::glsl_value(&fake.anime4k_dir(), "a-hq"))];
    expected.extend(switcher(&fake, "a-hq"));
    assert_eq!(extra(&fake), expected);
}

#[test]
fn flag_preset_starts_with_its_shaders() {
    let mut fake = Fake::new();
    remember_preset(&fake, "a-hq");
    assert_eq!(cli::run(&Args { anime4k: Some("b-fast".into()), ..no_menu() }, &mut fake), 0);
    assert_eq!(extra(&fake)[0], format!("--glsl-shaders={}", anime4k::glsl_value(&fake.anime4k_dir(), "b-fast")));
    assert!(extra(&fake).last().unwrap().ends_with("-active=b-fast"));
}

#[test]
fn state_dir_is_created_for_the_script() {
    let mut fake = Fake::new();
    assert!(!fake.settings.state_dir.exists());
    cli::run(&no_menu(), &mut fake);
    assert_eq!(fake.state_dir_at_play, [true]);
}

#[test]
fn user_arguments_come_last() {
    // mpv's last-wins rule must leave the final say with --mpv-args.
    let mut fake = Fake::new();
    let args = Args { anime4k: Some("c-fast".into()), mpv_args: Some("--glsl-shaders=mine.glsl".into()), ..no_menu() };
    assert_eq!(cli::run(&args, &mut fake), 0);
    assert_eq!(extra(&fake).last().unwrap(), "--glsl-shaders=mine.glsl");
}

#[test]
fn missing_files_warn_and_load_nothing() {
    // A cache directory that cannot be written must not pretend the shaders are on.
    let mut fake = Fake::new();
    fake.anime4k_fails = true;
    assert_eq!(cli::run(&Args { anime4k: Some("a-fast".into()), ..no_menu() }, &mut fake), 0);
    assert!(extra(&fake).is_empty());
    let warning = format!(
        "Could not write the Anime4K shader files to {} (disk full), playing without them.",
        fake.anime4k_dir().display()
    );
    assert!(fake.lines(Kind::Warn).iter().any(|l| l.starts_with(&warning)));
}

#[test]
fn missing_files_stay_quiet_when_anime4k_is_off() {
    let mut fake = Fake::new();
    fake.anime4k_fails = true;
    assert_eq!(cli::run(&no_menu(), &mut fake), 0);
    assert!(extra(&fake).is_empty());
    assert!(!fake.all().contains("Anime4K"));
}

// --- m17: the login hint ------------------------------------------------------------

#[test]
fn hint_without_token() {
    for mut fake in [Fake::new().gated(), Fake::new().all_failed(), Fake::new().no_hosters()] {
        cli::run(&browser_args(), &mut fake);
        assert!(fake.err().contains("Log in to avoid this: aniworld-cli --login"));
        assert!(!fake.err().contains("expired"));
    }
}

#[test]
fn expired_hint_with_token() {
    let mut fake = Fake::new().gated();
    fake.token = Some(TOKEN.into());
    cli::run(&browser_args(), &mut fake);
    let err = fake.err();
    assert!(err.contains("token has probably expired"));
    assert!(err.contains("(token ********************value)"));
    assert!(err.contains("--login again"));
    assert!(!err.contains(TOKEN));
}

#[test]
fn hosters_failure_with_token_has_no_login_hint() {
    for mut fake in [Fake::new().all_failed(), Fake::new().no_hosters()] {
        fake.token = Some(TOKEN.into());
        cli::run(&browser_args(), &mut fake);
        assert!(!fake.err().contains("--login"));
    }
}

#[test]
fn token_not_in_debug_output() {
    // A captcha that escapes the flow (not at resolve time) ends the run.
    let mut fake = Fake::new();
    fake.token = Some(TOKEN.into());
    fake.search_error = Some(Error::Captcha { url: "https://aniworld.to/r?t=x".into() });
    assert_eq!(cli::run(&Args { debug: true, ..args() }, &mut fake), 1);
    assert!(!fake.all().contains(TOKEN));
    assert!(fake.err().starts_with("aniworld.to asked for a Cloudflare captcha before handing out this stream. Wait"));
    assert!(fake.err().contains("token has probably expired"));
}

// --- flows Python only tested by hand ---------------------------------------------------

#[test]
fn full_interactive_run() {
    let mut fake = Fake::new().picks(&[
        Some("1 Naruto"),
        Some("Season 1"),
        Some("2"),
        Some("Japanese with English subtitles"),
        Some("next"),
        Some("quit"),
    ]);
    fake.stdout_tty = true;
    fake.results = vec![series("Naruto", "naruto"), series("Naruto Shippuden", "naruto-shippuden")];
    fake.seasons = BTreeMap::from([(1, 3), (2, 2)]);
    fake.hosters = vec![hoster("eng-sub"), hoster("ger-dub")];
    fake.answers = VecDeque::from([Some(""), Some("  "), Some(" naruto ")]);

    assert_eq!(cli::run(&Args::default(), &mut fake), 0);

    // The prompt comes back while the input is empty.
    let prompt = "\x1b[2K\r\x1b[1;36mSearch anime: \x1b[0m";
    assert_eq!(fake.prompts.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), [prompt; 3]);
    assert_eq!(fake.prompts[0].1, Abort { message: Some((Kind::Error, "Aborted.".into())), code: 0 });
    assert_eq!(fake.searches, ["naruto"]);
    let menus: Vec<&str> = fake.menus.iter().map(|m| m.message.as_str()).collect();
    assert_eq!(
        menus,
        [
            "Select anime:",
            "Select season:",
            "Select episode:",
            "Select language:",
            "Playing episode 2 of Naruto...",
            "Playing episode 3 of Naruto..."
        ]
    );
    assert_eq!(fake.menus[0].labels, ["1 Naruto", "2 Naruto Shippuden"]);
    assert_eq!(fake.menus[1].labels, ["Season 1", "Season 2"]);
    assert_eq!(fake.menus[2].labels, ["1", "2", "3"]);
    // Ordered by language priority, the pick carried to the next episode without a menu.
    assert_eq!(fake.menus[3].labels, ["German dub", "Japanese with English subtitles"]);
    assert_eq!(fake.resolved_langs, [Some("eng-sub".into()), Some("eng-sub".into())]);
    assert_eq!(fake.played(), ["Naruto – S01E02", "Naruto – S01E03"]);
    assert_eq!(fake.store().get_progress("naruto").unwrap().number, Some(3));

    // Cursor save before each episode, re-saved after the language menu, wiped after a good play.
    let first: Vec<Out> = fake.out.iter().skip_while(|o| **o != Out::Raw("\x1b7".into())).take(8).cloned().collect();
    let info = |s: &str| Out::Line(Kind::Info, s.into());
    assert_eq!(
        first,
        [
            Out::Raw("\x1b7".into()),
            info("Playing episode 2..."),
            info("Loading hosters..."),
            Out::Raw("\x1b[2A\x1b[J\x1b7".into()),
            info("Starting mpv..."),
            Out::Raw("\x1b8\x1b[J".into()),
            Out::Raw("\x1b7".into()),
            info("Playing episode 3..."),
        ]
    );
    assert_eq!(fake.out.last(), Some(&info("See you, Space Cowboy...")));
}

#[test]
fn no_tty_writes_no_escapes() {
    let mut fake = Fake::new().picks(&[Some("German dub"), Some("quit")]);
    fake.hosters = vec![hoster("eng-sub"), hoster("ger-dub")];
    assert_eq!(cli::run(&episode("1-1"), &mut fake), 0);
    assert!(!fake.out.iter().any(|o| matches!(o, Out::Raw(_))));
}

#[test]
fn lang_flag_skips_the_language_menu() {
    let mut fake = Fake::new().picks(&[Some("quit")]);
    fake.hosters = vec![hoster("eng-sub"), hoster("ger-dub")];
    assert_eq!(cli::run(&Args { lang: Some("eng-sub".into()), ..episode("1-1") }, &mut fake), 0);
    assert_eq!(fake.resolved_langs, [None]);
}

#[test]
fn resume_choose_other_and_abort() {
    let mut fake = Fake::new().picks(&[Some("Select another"), Some("3"), Some("quit")]);
    fake.remember(&series("Naruto", "naruto"), 1, 1);
    assert_eq!(cli::run(&args(), &mut fake), 0);
    assert_eq!(fake.played(), ["Naruto – S01E03"]);

    // Esc at the question ends quietly.
    let mut fake = Fake::new().picks(&[None]);
    fake.remember(&series("Naruto", "naruto"), 1, 1);
    assert_eq!(cli::run(&args(), &mut fake), 0);
    assert!(fake.plays.is_empty());
    assert_eq!(fake.err(), "");
}

#[test]
fn watchlist_with_no_menu_continues_the_last_series() {
    let mut fake = Fake::new();
    fake.remember(&series("Naruto", "naruto"), 1, 1);
    assert_eq!(cli::run(&Args { watchlist: true, no_menu: true, ..Default::default() }, &mut fake), 0);
    assert_eq!(fake.played(), ["Naruto – S01E02"]);
    assert!(fake.searches.is_empty());

    let mut fake = Fake::new();
    assert_eq!(cli::run(&Args { watchlist: true, no_menu: true, ..Default::default() }, &mut fake), 1);
    assert!(fake.err().starts_with("Your watchlist is empty."));
}

#[test]
fn watchlist_menu_shows_the_last_episode() {
    let mut fake = Fake::new().picks(&[Some("2 "), Some("Continue"), Some("quit")]);
    fake.remember(&series("Naruto", "naruto"), 1, 1);
    fake.remember(&series("One Piece", "one-piece"), 1, 3);
    // Same second: make the order deterministic.
    let mut data = fake.store().load();
    data["series"]["naruto"]["updated"] = "2026-01-02T00:00:00".into();
    data["series"]["one-piece"]["updated"] = "2026-01-01T00:00:00".into();
    fake.store().save(&data);
    assert_eq!(cli::run(&Args { watchlist: true, ..Default::default() }, &mut fake), 0);
    assert_eq!(fake.menus[0].labels, ["1 Naruto - last watched S01E01", "2 One Piece - last watched S01E03"]);
    // One Piece S01E03 was the last episode: the resume offer stays on it.
    assert_eq!(fake.menus[1].labels, ["Continue with S01E03", "Select another episode"]);
    assert_eq!(fake.played(), ["One Piece – S01E03"]);
}

#[test]
fn auto_mode_runs_to_the_season_end() {
    let mut fake = Fake::new();
    assert_eq!(cli::run(&Args { auto: true, ..episode("1-2") }, &mut fake), 0);
    assert_eq!(fake.played(), ["Naruto – S01E02", "Naruto – S01E03"]);
    let info = fake.lines(Kind::Info);
    assert_eq!(info.iter().filter(|l| **l == "Auto mode: next episode...").count(), 1);
    assert_eq!(info.last(), Some(&"End of season reached, auto mode stopped."));
    assert_eq!(fake.store().get_progress("naruto").unwrap().number, Some(3));
}

#[test]
fn episode_arg_errors() {
    for (value, message) in [
        ("1-9", "Episode 9 not found!"),
        ("5-1", "Season 5 not found!"),
        ("x", "Invalid --episode value 'x'. Expected season-episode, e.g. 1-3 (or 0-1 for movies)."),
    ] {
        let mut fake = Fake::new();
        assert_eq!(cli::run(&Args { no_menu: true, ..episode(value) }, &mut fake), 1);
        assert_eq!(fake.err(), message);
        assert!(fake.plays.is_empty());
    }
}

#[test]
fn no_menu_takes_the_first_real_season() {
    let mut fake = Fake::new();
    fake.seasons = BTreeMap::from([(0, 2), (2, 1)]);
    assert_eq!(cli::run(&no_menu(), &mut fake), 0);
    assert_eq!(fake.played(), ["Naruto – S02E01"]);
}

#[test]
fn no_results() {
    let mut fake = Fake::new();
    fake.results.clear();
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert_eq!(fake.err(), "No results found for 'naruto'!");
    let mut fake = Fake::new();
    fake.results.clear();
    assert_eq!(cli::run(&args(), &mut fake), 0);
}

#[test]
fn debug_prints_the_stream_and_plays_nothing() {
    let mut fake = Fake::new();
    fake.mpv = false; // not needed for --debug
    fake.stream.headers.push(("X-Note".into(), "it's \\ here".into()));
    assert_eq!(cli::run(&Args { debug: true, ..no_menu() }, &mut fake), 0);
    assert!(fake.plays.is_empty());
    assert_eq!(
        fake.lines(Kind::Plain),
        [
            "Stream URL: https://cdn/x.m3u8",
            "Headers: {'Referer': 'https://x/', 'User-Agent': 'ua', 'X-Note': \"it's \\\\ here\"}"
        ]
    );
    assert_eq!(fake.store().get_progress("naruto"), None);
}

#[test]
fn missing_mpv_names_the_install_command() {
    let mut fake = Fake::new();
    fake.mpv = false;
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert_eq!(fake.lines(Kind::Error), ["mpv not found!", aniworld_cli::player::install_hint().as_str()]);
    assert!(fake.searches.is_empty());
}

#[test]
fn network_error_detail_only_with_debug() {
    let mut fake = Fake::new();
    fake.search_error = Some(Error::Network("timed out".into()));
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert_eq!(fake.err(), "Network error. Is the site reachable?");

    let mut fake = Fake::new();
    fake.search_error = Some(Error::Network("timed out".into()));
    assert_eq!(cli::run(&Args { debug: true, ..no_menu() }, &mut fake), 1);
    assert_eq!(fake.err(), "Network error. Is the site reachable?\nnetwork error: timed out");
}

#[test]
fn captcha_escaping_the_flow_without_token() {
    let mut fake = Fake::new();
    fake.search_error = Some(Error::Captcha { url: "https://aniworld.to/r?t=x".into() });
    assert_eq!(cli::run(&no_menu(), &mut fake), 1);
    assert_eq!(fake.lines(Kind::Error)[1], "Log in to avoid this: aniworld-cli --login");
}
