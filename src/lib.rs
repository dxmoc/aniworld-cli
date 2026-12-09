//! aniworld-cli: stream anime from aniworld.to in the terminal with mpv.
//!
//! Based on ani-cli by pystardust (GPL-3.0): <https://github.com/pystardust/ani-cli>.
//! Pipeline: search -> series -> episode -> resolve -> extractors -> player.
//! Menus live in `cli`, all on-screen text in `i18n`.

pub mod anime4k;
pub mod args;
pub mod auth;
pub mod cli;
pub mod config;
pub mod episode;
pub mod extractors;
pub mod http;
pub mod i18n;
pub mod login;
pub mod models;
pub mod player;
pub mod real;
pub mod resolve;
pub mod search;
pub mod series;
pub mod site;
pub mod state;
pub mod term;
pub mod update;

/// The version shown by `--version` and compared by the update check.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
