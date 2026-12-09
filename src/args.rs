//! Command line (Python `build_parser`).

use clap::Parser;

#[derive(Parser, Debug, Clone, Default, PartialEq, Eq)]
// infer_long_args: argparse also takes unambiguous abbreviations like `--epi 1-3`.
// args_override_self: argparse keeps the last of a repeated option, so `--lang` in a shell alias can be overridden.
#[command(
    name = "aniworld-cli",
    version,
    about = "Stream anime from aniworld.to with mpv.",
    infer_long_args = true,
    args_override_self = true
)]
pub struct Args {
    /// search term (optional)
    pub query: Option<String>,
    /// language priority, e.g. ger-dub,ger-sub,eng-sub
    #[arg(long)]
    pub lang: Option<String>,
    /// hoster priority, comma-separated
    #[arg(long)]
    pub hoster: Option<String>,
    /// pick season-episode directly, e.g. 1-3 (or 0-1 for movies)
    #[arg(long, value_name = "S-E")]
    pub episode: Option<String>,
    /// use arguments only, no interactive menus
    #[arg(long)]
    pub no_menu: bool,
    /// auto mode: start the next episode after each one
    #[arg(long)]
    pub auto: bool,
    /// pick from recently watched series instead of searching
    #[arg(short = 'w', long)]
    pub watchlist: bool,
    /// path to mpv (default: the mpv bundled with the Windows release, else from PATH)
    #[arg(long)]
    pub player: Option<String>,
    /// extra mpv arguments, e.g. --mpv-args "--geometry=1280x720 --mute=yes"
    #[arg(long, value_name = "ARGS", allow_hyphen_values = true)]
    pub mpv_args: Option<String>,
    /// start with this Anime4K preset instead of the last one picked in mpv (Ctrl+a in mpv lists them)
    #[arg(long, value_name = "PRESET", value_parser = clap::builder::PossibleValuesParser::new(crate::anime4k::preset_ids()))]
    pub anime4k: Option<String>,
    /// resolve and print the stream URL and headers, do not start mpv
    #[arg(long)]
    pub debug: bool,
    /// save your aniworld.to remember_token cookie (avoids the captcha)
    #[arg(long)]
    pub login: bool,
    /// delete the saved login token
    #[arg(long)]
    pub logout: bool,
}
