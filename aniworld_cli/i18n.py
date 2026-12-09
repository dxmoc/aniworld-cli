"""All user-facing strings, in English.

Keep every on-screen string here so wording stays in one place. Use ``t`` for
lookups; values may contain ``{}`` placeholders for ``str.format``. Menu prompts
follow ani-cli's wording where it has an equivalent.
"""

from __future__ import annotations

STRINGS: dict[str, str] = {
    # Generic
    "goodbye": "See you, Space Cowboy...",
    "aborted": "Aborted.",
    "unexpected_error": "Unexpected error. Run with --debug for details.",
    # Search
    "search_prompt": "Search anime:",
    "searching": "Searching...",
    "no_results": "No results found for '{}'!",
    "choose_series": "Select anime:",
    # Seasons / episodes
    "loading_series": "Loading series...",
    "choose_season": "Select season:",
    "choose_episode": "Select episode:",
    "season_label": "Season {}",
    "movies_label": "Movies",
    "no_episodes": "No episodes found!",
    # Language selection
    "choose_language": "Select language:",
    "lang_ger-dub": "German dub",
    "lang_ger-sub": "Japanese with German subtitles",
    "lang_eng-sub": "Japanese with English subtitles",
    # Hoster / extraction
    "loading_hosters": "Loading hosters...",
    "resolving_hoster": "Resolving {}...",
    "extract_failed": "Could not resolve {}, trying the next hoster...",
    "stream_dead": "Stream from {} is not playable (e.g. 403), trying the next hoster...",
    "resolved_stream": "{} links fetched",
    # Player
    "mpv_missing": "mpv not found!",
    "mpv_hint_linux": "Install it with 'sudo pacman -S mpv', 'sudo apt install mpv' or 'sudo dnf install mpv'.",
    "mpv_hint_windows": (
        "Install it with 'scoop bucket add extras' and then 'scoop install mpv', "
        "or with 'winget install --id shinchiro.mpv'. Open a new terminal afterwards."
    ),
    "starting_player": "Starting mpv...",
    "player_failed": "mpv stopped with an error (exit code {}). Try another hoster with --hoster.",
    "shaders_missing": (
        "Anime4K shader files are missing from this install ({}), playing without "
        "them. Reinstall from the wheel, or load shaders yourself with "
        '--mpv-args "--glsl-shaders=..."'
    ),
    "fzf_missing": (
        "fzf not found! Install it ('sudo apt install fzf', 'scoop install fzf') "
        "or install aniworld-cli from the wheel, which ships fzf."
    ),
    # Post-playback menu
    "what_next": "Playing {} of {}...",
    "next_episode": "next",
    "replay_episode": "replay",
    "previous_episode": "previous",
    "other_episode": "select",
    "quit": "quit",
    "now_playing": "Playing {}...",
    "episode_label": "episode {}",
    # Resume / watchlist / auto mode
    "resume_prompt": "Resume?",
    "resume_continue": "Continue with {}",
    "resume_choose_other": "Select another episode",
    "choose_from_watchlist": "Select anime:",
    "watchlist_entry": "{} - last watched {}",
    "watchlist_empty": "Your watchlist is empty. Watch something first and it will show up here.",
    "auto_next": "Auto mode: next episode...",
    "auto_season_end": "End of season reached, auto mode stopped.",
    # Argument handling
    "episode_arg_invalid": "Invalid --episode value '{}'. Expected season-episode, e.g. 1-3 (or 0-1 for movies).",
    "episode_not_found": "Episode {} not found!",
    "season_not_found": "Season {} not found!",
    "no_query": "No search term given!",
    # Network / anti-bot
    "network_error": "Network error. Is the site reachable?",
    "blocked": (
        "The site did not return data (HTTP {}, {}). This is an IP block by its bot "
        "protection, not a missing result: the address this connection exits from is "
        "blocked. If you are on a VPN, reconnect to a different server and retry."
    ),
    "cloudflare_block": (
        "The site is behind a Cloudflare challenge. "
        "An external 'flaresolverr' service can help (not included)."
    ),
    "captcha_required": (
        "aniworld.to asked for a Cloudflare captcha before handing out this stream. "
        "Wait a few minutes and retry, or reconnect your VPN to a different server."
    ),
    "captcha_browser_opened": (
        "aniworld.to asked for a Cloudflare captcha before handing out this stream. "
        "Opened the episode in your browser: {}"
    ),
    "captcha_browser_url": (
        "aniworld.to asked for a Cloudflare captcha before handing out this stream. "
        "Watch the episode in a browser: {}"
    ),
    "hosters_browser_opened": (
        "All hosters failed to return a playable stream. "
        "Opened the episode in your browser: {}"
    ),
    "hosters_browser_url": (
        "All hosters failed to return a playable stream. "
        "Watch the episode in a browser: {}"
    ),
    "no_hosters_browser_opened": (
        "No matching hosters found! Opened the episode in your browser: {}"
    ),
    "no_hosters_browser_url": "No matching hosters found! Watch the episode in a browser: {}",
    # Login (the user's own remember_token cookie)
    "login_hint": "Log in to avoid this: aniworld-cli --login",
    "token_expired": (
        "You are logged in (token {}), but the captcha still came: your login token has "
        "probably expired. Run aniworld-cli --login again."
    ),
    "login_steps": (
        "Logged-in users get no captcha. To log in, copy your session cookie from your browser:\n"
        "  1. Log in at {0} in your browser.\n"
        "  2. Press F12 and open Application (Anwendung) > Cookies > {1} (Chrome, Edge)\n"
        "     or Storage (Web-Speicher) > Cookies > {1} (Firefox).\n"
        "  3. Copy the Value (Wert) of the cookie named remember_token.\n"
        "Other browsers (Brave, Opera, Safari): "
        "https://github.com/dxmoc/aniworld-cli#log-in-fixes-the-captcha"
    ),
    "login_prompt": "Paste the remember_token value (input is hidden): ",
    "login_checking": "Checking the token with aniworld.to...",
    "login_saved": "Logged in. Token {} verified and saved to {}",
    "login_rejected": (
        "aniworld.to rejected token {}: the value is wrong, expired, or was revoked by "
        '"log out everywhere". Nothing saved. Copy remember_token from your browser again.\n'
        "If your browser still shows you as logged in, log out there and log in again, "
        "then copy remember_token again."
    ),
    "login_unverified": (
        "Could not verify the token with aniworld.to right now (site not reachable or "
        "blocked). Token {} saved to {} anyway."
    ),
    "login_start_countdown": "Starting aniworld-cli in {}... (Enter: start now, Ctrl+C: quit)",
    "login_empty": "No token entered, nothing saved.",
    "login_invalid": (
        "That does not look like a remember_token value (it contains spaces), nothing saved. "
        "Copy only the Value field of the cookie."
    ),
    "login_save_failed": "Could not save the token to {}: {}",
    "logout_done": "Logged out. Deleted token {}",
    "logout_none": "No saved token found.",
    "logout_env_set": "ANIWORLD_TOKEN is still set in your environment and will be used.",
    # Update check
    "update_available": "Update available: {} (installed {}). Run: {}",
    "update_prompt": "Update available: {} (installed {}). Update now? [Y/n] ",
    "update_done": "Updated to {}. Start aniworld-cli again.",
    "update_handed_off": "The update starts as soon as aniworld-cli has closed. Start it again when the installer says Done.",
    "update_failed": "Update failed. Run it yourself: {}",
    # Debug
    "debug_stream_url": "Stream URL: {}",
    "debug_headers": "Headers: {}",
}


def t(key: str, *args: object) -> str:
    """Look up a string and optionally ``format`` it."""
    text = STRINGS.get(key, key)
    if args:
        return text.format(*args)
    return text
