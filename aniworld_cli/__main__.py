# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# Based on ani-cli by pystardust: https://github.com/pystardust/ani-cli

"""Entry point and argparse wiring."""

from __future__ import annotations

import argparse
import sys

from . import __version__, i18n


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog="aniworld-cli",
        description="Stream anime from aniworld.to with mpv.",
    )
    p.add_argument("query", nargs="?", help="search term (optional)")
    p.add_argument("--lang", help="language priority, e.g. ger-dub,ger-sub,eng-sub")
    p.add_argument("--hoster", help="hoster priority, comma-separated")
    p.add_argument(
        "--episode",
        metavar="S-E",
        help="pick season-episode directly, e.g. 1-3 (or 0-1 for movies)",
    )
    p.add_argument(
        "--no-menu",
        action="store_true",
        help="use arguments only, no interactive menus",
    )
    p.add_argument(
        "--auto",
        action="store_true",
        help="auto mode: start the next episode after each one",
    )
    p.add_argument(
        "--watchlist",
        "-w",
        action="store_true",
        help="pick from recently watched series instead of searching",
    )
    p.add_argument(
        "--player",
        help="path to mpv (default: the mpv bundled with the Windows release, else from PATH)",
    )
    p.add_argument(
        "--mpv-args",
        metavar="ARGS",
        help="extra mpv arguments, e.g. --mpv-args \"--geometry=1280x720 --mute=yes\"",
    )
    p.add_argument(
        "--debug",
        action="store_true",
        help="resolve and print the stream URL and headers, do not start mpv",
    )
    p.add_argument(
        "--login",
        action="store_true",
        help="save your aniworld.to remember_token cookie (avoids the captcha)",
    )
    p.add_argument("--logout", action="store_true", help="delete the saved login token")
    p.add_argument("--version", action="version", version=f"aniworld-cli {__version__}")
    return p


def _apply_env_overrides(args: argparse.Namespace) -> None:
    """Let --lang / --hoster feed config via env, the documented override path."""
    import os

    if args.lang:
        os.environ["ANIWORLD_LANG"] = args.lang
    if args.hoster:
        os.environ["ANIWORLD_HOSTER"] = args.hoster


def _login() -> int:
    """Read the user's remember_token without echo and save it."""
    import getpass
    from urllib.parse import urlparse

    from . import auth, config

    host = urlparse(config.BASE_URL).hostname or config.BASE_URL
    print(i18n.t("login_steps", config.BASE_URL, host), flush=True)
    try:
        token = auth.normalize_token(getpass.getpass(i18n.t("login_prompt")))
    except (KeyboardInterrupt, EOFError):
        print()
        print(i18n.t("aborted"))
        return 130
    problem = auth.validate_token(token)
    if problem:
        print(i18n.t(problem))
        return 1
    masked = auth.mask_token(token)
    print(i18n.t("login_checking"), flush=True)
    verified = auth.check_token(token)
    if verified is False:
        print(i18n.t("login_rejected", masked))
        return 1
    try:
        path = auth.save_token(token)
    except OSError as exc:
        print(i18n.t("login_save_failed", auth.token_file(), exc.strerror or exc))
        return 1
    print(i18n.t("login_saved" if verified else "login_unverified", masked, path))
    return 0


def _wait_enter(timeout: float) -> bool:
    """Wait up to ``timeout`` seconds; True if Enter was pressed, other keys are ignored."""
    import time

    deadline = time.monotonic() + timeout
    if sys.platform.startswith("win"):
        import msvcrt

        while time.monotonic() < deadline:
            while msvcrt.kbhit():
                key = msvcrt.getwch()
                if key in ("\x00", "\xe0"):  # arrow and function keys come as two codes
                    msvcrt.getwch()
                elif key == "\x03":
                    raise KeyboardInterrupt
                elif key in ("\r", "\n"):
                    print()  # getwch does not echo
                    return True
            time.sleep(0.05)
        return False

    import select

    # The terminal is line-buffered: stdin becomes readable once Enter is pressed.
    while (left := deadline - time.monotonic()) > 0:
        if select.select([sys.stdin], [], [], left)[0]:
            sys.stdin.readline()  # swallow the line so it does not reach the search prompt
            return True
    return False


def _countdown(seconds: int = 5) -> bool:
    """Count down in place before starting the CLI; False if the user quit with Ctrl+C."""
    try:
        for left in range(seconds, 0, -1):
            sys.stdout.write("\r\33[2K" + i18n.t("login_start_countdown", left))
            sys.stdout.flush()
            if _wait_enter(1.0):
                return True
    except KeyboardInterrupt:
        print()
        return False
    print()
    return True


def _require_login() -> bool:
    """Run the login flow once when an interactive start finds no token.

    Returns True to go on with the normal start (a token exists, was just
    saved, or this is not an interactive terminal), False to stop.
    """
    from . import auth

    if not (sys.stdin.isatty() and sys.stdout.isatty()) or auth.load_token() is not None:
        return True
    print(i18n.t("login_required_intro"), flush=True)
    if _login() == 0:
        return True
    print(i18n.t("login_required"), file=sys.stderr)
    return False


def _logout() -> int:
    import os

    from . import auth

    saved = auth.saved_token() or ""
    if auth.delete_token():
        print(i18n.t("logout_done", auth.mask_token(saved)))
    else:
        print(i18n.t("logout_none"))
    if os.environ.get("ANIWORLD_TOKEN", "").strip():
        print(i18n.t("logout_env_set"))
    return 0


def _force_utf8_stdio() -> None:
    """Avoid mojibake for non-ASCII titles on legacy Windows consoles."""
    if sys.platform.startswith("win"):
        import os

        os.system("")  # noqa: S605,S607 - switches the console into ANSI escape mode
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is not None:
            try:
                reconfigure(encoding="utf-8")
            except (ValueError, OSError):
                pass


def _join_mpv_args(argv: list[str]) -> list[str]:
    """Turn ``--mpv-args --geometry=…`` into ``--mpv-args=--geometry=…``.

    mpv arguments almost always start with a dash, and argparse reads a value
    that begins with one as the *next option*, so the documented
    ``--mpv-args "--mute=yes"`` form would fail with "expected one argument".
    Both spellings work through this rewrite.
    """
    out: list[str] = []
    index = 0
    while index < len(argv):
        token = argv[index]
        if token == "--mpv-args" and index + 1 < len(argv):
            out.append("--mpv-args=" + argv[index + 1])
            index += 2
            continue
        out.append(token)
        index += 1
    return out


def main(argv: list[str] | None = None) -> int:
    _force_utf8_stdio()
    raw = list(sys.argv[1:] if argv is None else argv)
    args = build_parser().parse_args(_join_mpv_args(raw))
    _apply_env_overrides(args)
    if args.login:
        code = _login()
        if code != 0 or not (sys.stdin.isatty() and sys.stdout.isatty()) or not _countdown():
            return code
    if args.logout:
        return _logout()
    if not args.login and not _require_login():
        return 1

    # Import after env overrides so config picks them up.
    import requests

    from . import cli
    from .http import Blocked, CaptchaRequired

    try:
        return cli.run(args)
    except KeyboardInterrupt:
        print()
        print(i18n.t("goodbye"))
        return 130
    except Blocked as blocked:
        cli.error(i18n.t("blocked", blocked.status, blocked.protection))
        if blocked.is_cloudflare:
            cli.error(i18n.t("cloudflare_block"))
        return 1
    except CaptchaRequired:
        cli.error(i18n.t("captcha_required"))
        cli.login_hint()
        return 1
    except requests.RequestException:
        if args.debug:
            raise
        cli.error(i18n.t("network_error"))
        return 1
    except Exception:  # noqa: BLE001 - never show a raw traceback to the user
        if args.debug:
            raise
        cli.error(i18n.t("unexpected_error"))
        return 1


if __name__ == "__main__":
    sys.exit(main())
