<h1 align="center">aniworld-cli</h1>

<p align="center">
  Stream anime from <a href="https://aniworld.to">aniworld.to</a> in your terminal, with the look and feel of
  <a href="https://github.com/pystardust/ani-cli">ani-cli</a>.
</p>

<p align="center"><a href="https://aniworld-cli.pages.dev"><b>aniworld-cli.pages.dev</b></a></p>

<p align="center">
  <a href="https://github.com/dxmoc/aniworld-cli/actions/workflows/tests.yml"><img src="https://github.com/dxmoc/aniworld-cli/actions/workflows/tests.yml/badge.svg" alt="tests"></a>
  <a href="https://github.com/dxmoc/aniworld-cli/releases/latest"><img src="https://img.shields.io/github/v/release/dxmoc/aniworld-cli" alt="release"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange" alt="Rust 1.88+">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-green" alt="GPL-3.0-or-later"></a>
</p>

<details>
<summary><b>Demo</b> (click to expand)</summary>
<br>
<p align="center"><img src="docs/demo.gif" alt="aniworld-cli demo" width="800"></p>
</details>

## Features

- **fzf menus like ani-cli**: type to filter, arrows to move, Enter to pick.
  fzf ships with the release builds and comes along with Nix, there is nothing
  extra to install (only `cargo install` needs fzf on your `PATH`).
- **Series, season (including movies), episode**, then a language menu when an
  episode offers more than one (German dub, German subtitles, English
  subtitles). Your language choice carries over to the next episodes.
  Episodes and movies are listed with their titles, so you can filter by name.
- **After playback**: `next`, `replay`, `previous`, `select`, `quit`, just like ani-cli.
- **Resume**: picking a series again offers to continue with the episode after
  the one you watched last, into the next season when one ends.
- **Watchlist** (`-w`): jump back into a series you watched without searching.
- **Binge mode** (`--auto`): plays the next episode automatically until the season
  ends or an episode fails to play.
- **Hoster fallback**: tries VOE, then Vidmoly. Every stream is checked before
  mpv starts, so a hoster that hands out dead (403) segments is skipped instead
  of stalling the player.
- **mpv only**: streaming, no downloads. mpv shows `Series – S01E03 – Episode title` as the title.
- **Update hint**: on every start it checks GitHub for a newer release and offers
  to update with the install script you used, or with `cargo install` if you
  installed with Cargo (with `--no-menu` it prints the command instead). A
  release build you unpacked yourself only gets a notice with a link to the
  releases page; nothing runs.
  The check waits at most 1.5 seconds; when GitHub is slow, offline or
  rate-limited it quietly uses the last known release. It is skipped when the output is not
  a terminal and for Nix installs.

## Install

### Quick install

**Linux** (x86_64 and arm64; installs mpv with your package manager if it is
missing, asking for `sudo`):

```bash
curl -fsSL https://raw.githubusercontent.com/dxmoc/aniworld-cli/main/install.sh | bash
```

**Windows** (PowerShell, mpv is included):

```powershell
irm https://raw.githubusercontent.com/dxmoc/aniworld-cli/main/install.ps1 | iex
```

Run the same command again to update. The Linux script supports apt, dnf,
pacman and zypper (on NixOS it uses your Nix profile, see [With Nix](#1-aniworld-cli)). It downloads
`aniworld-cli-linux-<arch>.tar.gz` (a static build with fzf) from the latest
release, checks it against `SHA256SUMS` and unpacks it into `~/.local/share/aniworld-cli` (or
`$XDG_DATA_HOME/aniworld-cli`) with a link in `~/.local/bin`. The Windows
script downloads `aniworld-cli-windows.zip` from the latest release (aniworld-cli
with fzf and mpv), checks it the same way, unpacks it to `%LOCALAPPDATA%\aniworld-cli`
and adds that to your `PATH`.
Windows may warn about an unknown publisher because the exe is not signed.

To uninstall, delete `~/.local/share/aniworld-cli` (or `$XDG_DATA_HOME/aniworld-cli`)
and `~/.local/bin/aniworld-cli` on Linux, or `%LOCALAPPDATA%\aniworld-cli` and its `PATH` entry on Windows.
The Anime4K cache in `~/.cache/aniworld-cli` (Linux) and your watch history
(see [Environment variables](#environment-variables)) stay until you delete them too.

### Updating from the Python version

Versions up to 0.4.1 were written in Python. If you installed with `install.sh`
or `install.ps1`, there is nothing to do: the update prompt, or running the
install command again, replaces the old install, and your watch history and
login stay. If you installed with pipx or pip, remove that first, since the Rust
version is not a Python package (the update prompt of the Python version fails
for these): `pipx uninstall aniworld-cli` (or `pip uninstall aniworld-cli`), then
use the quick install above or `cargo install`.

### Manual install

You need **[mpv](https://mpv.io/)** and **[fzf](https://github.com/junegunn/fzf)** on your `PATH`.

#### 1. aniworld-cli

With Cargo ([Rust](https://rustup.rs/) 1.88 or newer); run it again to update:

```bash
cargo install --locked --git https://github.com/dxmoc/aniworld-cli
```

Or take a build from the [releases page](https://github.com/dxmoc/aniworld-cli/releases/latest)
and unpack it anywhere; it brings its own fzf, keep that next to `aniworld-cli`.
It tells you when a new release is out; update by unpacking that one the same way.

With Nix (flakes enabled; mpv and fzf come along). Try it without installing:

```bash
nix run github:dxmoc/aniworld-cli
```

Install into your profile (this is what `install.sh` does on NixOS), update with
`nix profile upgrade aniworld-cli`:

```bash
nix profile add github:dxmoc/aniworld-cli
```

On NixOS you can also add it to your system flake:

```nix
inputs.aniworld-cli = {
  url = "github:dxmoc/aniworld-cli";
  inputs.nixpkgs.follows = "nixpkgs";
};

environment.systemPackages = [
  inputs.aniworld-cli.packages.${pkgs.stdenv.hostPlatform.system}.default
];
```

Update it with `nix flake update aniworld-cli` and a rebuild.

#### 2. mpv and fzf

| System | Command |
|---|---|
| Arch / Manjaro | `sudo pacman -S mpv fzf` |
| Debian / Ubuntu / WSL | `sudo apt install mpv fzf` |
| Fedora | `sudo dnf install mpv fzf` |
| Windows (Scoop) | `scoop bucket add extras` then `scoop install mpv fzf` |
| Windows (winget) | `winget install --id shinchiro.mpv` and `winget install --id junegunn.fzf` |

After installing on Windows, open a **new** terminal so the updated `PATH`
applies. The winget package does not add mpv to `PATH` by itself: add its folder
(e.g. `C:\Program Files\MPV Player`) or pass `--player "C:\Program Files\MPV Player\mpv.exe"`.
Check with `mpv --version` and `fzf --version`.

Tested in CI on Linux and Windows (mpv and fzf from Scoop, and the release zip).
macOS should work with `cargo install` or Nix but is untested; there is no macOS
release build. In WSL, mpv needs a GUI backend (WSLg on Windows 11) to open a window.

## Usage

```bash
aniworld-cli                       # asks for a search term
aniworld-cli "frieren"             # search, then pick series, season, episode
aniworld-cli -w                    # pick from series you watched before
aniworld-cli "frieren" --auto      # binge the season
aniworld-cli "frieren" --lang eng-sub
aniworld-cli "frieren" --no-menu --episode 1-3   # straight to S01E03
aniworld-cli -w --no-menu          # continue the most recent series
```

### Keys in the menus

| Key | Action |
|---|---|
| typing | filter the list (fuzzy, like fzf) |
| Up / Down, Ctrl-K / Ctrl-J | move (wraps around) |
| Enter | pick |
| Esc, Ctrl-C | abort (in the menu after playback: quit) |

Menus with a single entry, such as a series with one season, are skipped.

### Options

| Option | Meaning |
|---|---|
| `query` | search term (asked for if missing) |
| `-w`, `--watchlist` | pick from series you watched before instead of searching |
| `--episode S-E` | pick season and episode directly, e.g. `1-3` (`0-1` = first movie) |
| `--no-menu` | no interactive menus, use arguments and defaults only |
| `--auto` | play the next episode automatically until the season ends; stops when an episode fails |
| `--lang LIST` | language priority, e.g. `ger-dub,ger-sub,eng-sub`; skips the language menu and never uses languages missing from the list |
| `--hoster LIST` | hoster priority, comma-separated, e.g. `Vidmoly,VOE` |
| `--player PATH` | path to mpv (default: the mpv bundled with the Windows release, otherwise from `PATH`) |
| `--mpv-args ARGS` | extra mpv arguments in one string, e.g. `--mpv-args "--geometry=1280x720 --mute=yes"` |
| `--anime4k PRESET` | start with this Anime4K preset; Ctrl+a in mpv picks one too (see below) |
| `--login` | save your aniworld.to login token (see [Log in](#log-in-fixes-the-captcha)) |
| `--logout` | delete the saved login token |
| `--debug` | print the stream URL and headers instead of starting mpv; shows full error details |
| `--version` | print the version |

Language tokens: `ger-dub` (German dub), `ger-sub` (German subtitles),
`eng-sub` (English subtitles). Default order: `ger-dub,ger-sub,eng-sub`.

### Anime4K in the player

Press **Ctrl+a** while an episode plays to pick an
[Anime4K](https://github.com/bloc97/Anime4K) upscaler from a list, with the modes
from the official Anime4K instructions:

| Preset | For |
|---|---|
| None (Disabled) | the default |
| Anime4K A | very blurry or compressed sources |
| Anime4K B | blurry sources with ringing |
| Anime4K C | crisp, sharp sources |
| Anime4K AA, BB, CA | the same with a second restore pass |

Each comes as **Fast** (most GPUs) and **HQ** (strong GPUs; drops frames on a
laptop iGPU). The pick applies at once and aniworld-cli remembers it for the
next episodes. Direct keys as in the upstream instructions: **Ctrl+1** to
**Ctrl+6** = A, B, C, AA, BB, CA (keeping Fast or HQ), **Ctrl+0** = off.

Anime4K runs on the graphics card, through mpv's GPU output. Without one (a VM
without GPU, a software renderer) mpv falls back to an output that cannot run
shaders; the player then says "no effect here" next to the preset name.

The list needs mpv 0.39 or newer (the Windows release ships 0.41); on older mpv
Ctrl+a steps through the presets instead. Your own mpv config stays untouched:
aniworld-cli adds one script with `--scripts-append`, and keys you bound
yourself win. The shaders and that script are built into aniworld-cli and
written to `~/.cache/aniworld-cli/anime4k` (or `$XDG_CACHE_HOME/aniworld-cli/anime4k`;
`%LOCALAPPDATA%\aniworld-cli\anime4k` on Windows) before mpv starts. To move the list to another key, put
`Alt+a script-binding aniworld_anime4k/menu` in your `input.conf`.

`--anime4k PRESET` starts one run with a preset instead of the remembered one
(`off`, `a-fast` ... `ca-fast`, `a-hq` ... `ca-hq`):

```bash
aniworld-cli "frieren" --anime4k a-fast
```

`--mpv-args` comes last, so mpv's last-wins rule still gives you the final say.

### Environment variables

| Variable | Effect |
|---|---|
| `ANIWORLD_LANG` | language priority, like `--lang` (but the language menu is still shown; `--lang` wins if both are set) |
| `ANIWORLD_HOSTER` | hoster priority, like `--hoster` (`--hoster` wins if both are set) |
| `ANIWORLD_TOKEN` | your aniworld.to `remember_token` cookie; overrides the token saved with `--login` |
| `ANIWORLD_STATE_DIR` | where resume and watchlist data (and the update-check cache) is stored |
| `ANIWORLD_BASE_URL` | override the site URL |
| `ANIWORLD_UA` | custom User-Agent |
| `HTTPS_PROXY`, `HTTP_PROXY` | send aniworld-cli's requests through this proxy, e.g. `http://127.0.0.1:8080`; on Windows the system proxy works too |

Resume and watchlist data lives in `state.json` (the login token in `token`
beside it) under `%APPDATA%\aniworld-cli` on Windows and `~/.config/aniworld-cli` (or
`$XDG_CONFIG_HOME`) on Linux and macOS, also for Cargo, install.sh and Nix
installs. `ANIWORLD_STATE_DIR` overrides it.

### Log in (fixes the captcha)

Logging in is optional: right now aniworld.to hands out the hoster links without a
captcha. When it does put a captcha in front of them (it did for anonymous
visitors, mostly on VPN and datacenter IPs), aniworld-cli opens the episode in
your browser and points here. aniworld.to shows no captcha to logged-in users.
aniworld-cli can use your own account's login cookie; it does not solve or
bypass the captcha.

1. Log in at https://aniworld.to in your browser.
2. Open the developer tools and find the cookie `remember_token` for aniworld.to
   (German UI names in brackets):

   | Browser | Open with | Then |
   |---|---|---|
   | Chrome, Edge, Brave, Opera | F12 or Ctrl+Shift+I (macOS: Cmd+Option+I) | Application (Anwendung) > Storage (Speicher) > Cookies > https://aniworld.to |
   | Firefox | F12 or Ctrl+Shift+I (macOS: Cmd+Option+I) | Storage (Web-Speicher) > Cookies > https://aniworld.to |
   | Safari (macOS) | first enable the Develop menu: Safari > Settings (Einstellungen) > Advanced (Erweitert) > Show features for web developers (Funktionen für Webentwickler anzeigen); then Develop (Entwickler) > Show Web Inspector (Webinformationen einblenden), or Cmd+Option+I | Storage (Speicher) > Cookies > aniworld.to |

   Older Safari versions call the setting "Show Develop menu in menu bar"
   (Menü „Entwickler“ in der Menüleiste anzeigen).
3. Copy the Value (Wert) of the cookie named `remember_token`. Leave it as shown,
   including any `%3D` and similar.

Then run `aniworld-cli --login` and paste it (the input is hidden). A pasted
`remember_token=...;` line or surrounding quotes are cleaned up automatically.
The token is checked against aniworld.to first: a rejected token is not saved;
if the site cannot be reached, it is saved with a warning. It is saved as
`token` next to `state.json` (readable only by you) and sent only to
aniworld.to. Messages never show more than 5 characters of it, not even with
`--debug`: the last 5 of the cookie's per-token signature (`mac`), so you can
tell tokens apart, or the token's last 5 if it is not in that format.
`aniworld-cli --logout` deletes it. If the captcha comes back, the token has
expired: log in again.

The token gives access to your aniworld.to account: treat it like a password and
do not share it. Logging out or changing the password does not invalidate it;
the site's "log out everywhere" option does (tested). Run `aniworld-cli --login`
again afterwards.

## Troubleshooting

| Message or symptom | Fix |
|---|---|
| `mpv not found!` | Install mpv (see above) or pass `--player <path>`. |
| `fzf not found!` | Only happens with `cargo install` or a release build without its `fzf`. Install fzf (see above) or use the release build, which ships it. |
| `All hosters failed to return a playable stream` | The hosters are down for this episode. The episode page is opened in your browser (or its URL printed when no browser is usable), the same way as for the captcha below. Try again later or pick another language with `--lang`. |
| `The site did not return data (HTTP ...)` | Your IP is blocked by the site's bot protection. On a VPN, reconnect to a different server. |
| `aniworld.to asked for a Cloudflare captcha` | The site can gate its hoster links behind a Cloudflare Turnstile check that only a real browser can pass; aniworld-cli does not solve it. The episode page is opened in your default browser so you can watch there (in `--auto` mode once, then auto mode stops). Without a usable browser (SSH, headless) only the URL is printed: open it on a machine with a browser. [Logging in](#log-in-fixes-the-captcha) avoids the captcha. |
| `The site is behind a Cloudflare challenge` | The site is blocking automated access. An external [FlareSolverr](https://github.com/FlareSolverr/FlareSolverr) service can help (not included). |
| Garbled characters on Windows | aniworld-cli writes Unicode to the console whatever the code page. Codes like `←[1;34m` instead of colors mean a console without escape code support (before Windows 10): use Windows Terminal. |
| No mpv window in WSL | WSL needs a GUI backend (WSLg on Windows 11). `--debug` still resolves the URL. |

## Hoster status

aniworld.to changes hosters and their embed pages regularly. Last checked **2026-10-21**:

| Hoster | Status |
|---|---|
| VOE | working |
| Vidmoly | working |
| Doodstream | removed, embed is behind a Cloudflare Turnstile CAPTCHA |
| Filemoon | removed, needs a headless browser |
| Vidoza, SpeedFiles, Streamtape | removed, no longer offered by the site |

VOE and Vidmoly covered every episode in a live survey, so the removed hosters
cost no real coverage. A new hoster is one module in `src/extractors/`,
see the extractor contract in `src/extractors/mod.rs`.

## Development

```bash
git clone https://github.com/dxmoc/aniworld-cli.git
cd aniworld-cli
cargo test
```

The tests run offline against saved pages in `tests/fixtures/`. For a live check
without starting mpv: `aniworld-cli "naruto" --no-menu --episode 1-1 --debug`
should print a `master.m3u8` URL.

Code path: `src/search.rs` -> `series.rs` / `episode.rs` -> `resolve.rs` ->
`extractors/<hoster>.rs` -> `player.rs`. Menus live in `cli.rs`, all on-screen
text in `i18n.rs`.

## Credits and license

aniworld-cli is a derivative work of [ani-cli](https://github.com/pystardust/ani-cli)
by pystardust and contributors (GPL-3.0). Changes from the original: rewritten in
Rust, ported to aniworld.to, season/episode/language menus, resume and
watchlist, binge mode, liveness-checked hoster fallback.

Licensed under the **GNU GPL v3.0 or later**, see [LICENSE](LICENSE).
Copyright © 2026 dxmoc.

The bundled `.glsl` files in `assets/anime4k/` are unmodified
[bloc97/Anime4K](https://github.com/bloc97/Anime4K), MIT licensed (see
`THIRD-PARTY.md` in that directory). The release builds ship the official
[fzf](https://github.com/junegunn/fzf) binary (MIT, see `LICENSE-fzf`), the
Windows zip also the official [mpv](https://github.com/mpv-player/mpv) build.

This is a client-side access tool and hosts no content. You are responsible for
using it lawfully.
