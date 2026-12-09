// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// Based on ani-cli by pystardust: https://github.com/pystardust/ani-cli

//! Entry point: argument parsing, --login / --logout, then `cli::run`.
//! Port of `aniworld_cli/__main__.py`.

use std::time::Duration;

use aniworld_cli::args::Args;
use aniworld_cli::config::{Settings, env_var};
use aniworld_cli::real::RealDeps;
use aniworld_cli::term::{self, Abort, Kind};
use aniworld_cli::{auth, cli, login};
use clap::Parser;

/// The real terminal, site and CLI behind `login::Io`.
struct Terminal;

impl login::Io for Terminal {
    fn line(&mut self, kind: Kind, text: &str) {
        term::print_line(kind, text)
    }
    fn raw(&mut self, text: &str) {
        term::raw(text)
    }
    fn read_hidden(&mut self, prompt: &str, abort: Abort) -> Option<String> {
        term::read_hidden(prompt, abort)
    }
    fn check_token(&mut self, settings: &Settings, token: &str) -> Option<bool> {
        auth::check_token(&settings.base_url, &settings.user_agent, token)
    }
    fn stdin_tty(&self) -> bool {
        term::stdin_is_tty()
    }
    fn stdout_tty(&self) -> bool {
        term::stdout_is_tty()
    }
    fn wait_enter(&mut self, timeout: Duration, abort: Abort) -> bool {
        term::wait_enter(timeout, abort)
    }
    fn run_cli(&mut self, args: &Args) -> i32 {
        cli::run(args, &mut RealDeps::new(args))
    }
}

fn main() {
    term::enable_ansi();
    let args = Args::parse();
    term::install_interrupt_handler();
    // Python caught every unexpected exception: one line instead of a raw traceback,
    // the traceback with --debug (re-raised), exit code 1 either way.
    let debug = args.debug;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() == Some("main") {
            if debug {
                default_hook(info);
            } else {
                term::print_line(Kind::Error, &aniworld_cli::t!("unexpected_error"));
            }
            std::process::exit(1);
        }
    }));
    let settings = Settings::from_env(args.lang.as_deref(), args.hoster.as_deref());
    let code = login::run(&args, &settings, env_var("ANIWORLD_TOKEN").as_deref(), &mut Terminal);
    std::process::exit(code);
}
