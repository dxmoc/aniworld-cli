use aniworld_cli::args::Args;
use clap::Parser;
use clap::error::ErrorKind;

fn parse(argv: &[&str]) -> Result<Args, clap::Error> {
    Args::try_parse_from(std::iter::once("aniworld-cli").chain(argv.iter().copied()))
}

#[test]
fn parser_defaults() {
    let args = parse(&[]).unwrap();
    assert_eq!(args.query, None);
    assert!(!args.debug);
    assert!(!args.no_menu);
}

#[test]
fn parser_full() {
    let args = parse(&["naruto", "--episode", "1-1", "--no-menu", "--debug", "--lang", "eng-sub"]).unwrap();
    assert_eq!(args.query.as_deref(), Some("naruto"));
    assert_eq!(args.episode.as_deref(), Some("1-1"));
    assert!(args.no_menu);
    assert!(args.debug);
    assert_eq!(args.lang.as_deref(), Some("eng-sub"));
}

#[test]
fn mpv_args_accepts_a_value_that_starts_with_a_dash() {
    let both = parse(&["--mpv-args", "--geometry=1400x850", "frieren"]).unwrap();
    assert_eq!(both.mpv_args.as_deref(), Some("--geometry=1400x850"));
    assert_eq!(both.query.as_deref(), Some("frieren"));

    let glued = parse(&["--mpv-args=--mute=yes"]).unwrap();
    assert_eq!(glued.mpv_args.as_deref(), Some("--mute=yes"));

    let other = parse(&["--lang", "ger-dub", "frieren"]).unwrap();
    assert_eq!(other.lang.as_deref(), Some("ger-dub"));
    assert_eq!(other.query.as_deref(), Some("frieren"));
}

#[test]
fn flag_accepts_every_preset() {
    for preset in aniworld_cli::anime4k::preset_ids() {
        let args = parse(&["--no-menu", "--anime4k", preset, "frieren"]).unwrap();
        assert_eq!(args.anime4k.as_deref(), Some(preset));
    }
}

#[test]
fn flag_rejects_an_unknown_preset() {
    let err = parse(&["--anime4k", "fast", "frieren"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidValue);
    assert_eq!(err.exit_code(), 2);
}

#[test]
fn version_text() {
    let err = parse(&["--version"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::DisplayVersion);
    assert_eq!(err.to_string(), format!("aniworld-cli {}\n", aniworld_cli::VERSION));
}

#[test]
fn unambiguous_abbreviations_work() {
    let args = parse(&["--epi", "1-3", "--no-m", "--watch"]).unwrap();
    assert_eq!(args.episode.as_deref(), Some("1-3"));
    assert!(args.no_menu);
    assert!(args.watchlist);
    assert!(parse(&["--lo"]).is_err(), "--lo could be --login or --logout");
}

#[test]
fn a_repeated_option_keeps_the_last_value() {
    // alias ani='aniworld-cli --lang ger-sub', then `ani --lang eng-sub`
    let args = parse(&["--lang", "ger-sub", "--no-menu", "--lang", "eng-sub", "--no-menu"]).unwrap();
    assert_eq!(args.lang.as_deref(), Some("eng-sub"));
    assert!(args.no_menu);
    let args = parse(&["--mpv-args", "--mute=yes", "--mpv-args", "--fs", "frieren"]).unwrap();
    assert_eq!(args.mpv_args.as_deref(), Some("--fs"));
    assert_eq!(args.query.as_deref(), Some("frieren"));
}
