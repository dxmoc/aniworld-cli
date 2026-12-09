#!/usr/bin/env bash
# Install or update aniworld-cli on Linux:
#   curl -fsSL https://raw.githubusercontent.com/dxmoc/aniworld-cli/main/install.sh | bash
#
# Installs mpv with the system package manager, then the latest release build
# (aniworld-cli with fzf) into its own folder. Run it again to update; it also
# replaces an install of the old Python version. Uninstall:
#   rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/aniworld-cli" ~/.local/bin/aniworld-cli
#
# On NixOS it installs the flake into your Nix profile instead (mpv and fzf come
# along). Uninstall: nix profile remove aniworld-cli
set -euo pipefail

REPO="dxmoc/aniworld-cli"
# One line on purpose: tests point it at a local fake release with sed.
RELEASES="https://github.com/$REPO/releases"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/aniworld-cli"
BIN_DIR="$HOME/.local/bin"

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

# Name part of the release asset for this machine.
release_arch() {
    case "$(uname -m)" in
        x86_64 | amd64) echo x86_64 ;;
        aarch64 | arm64) echo arm64 ;;
        *) die "There is no release build for $(uname -m). Build it from source instead, see https://github.com/$REPO#manual-install" ;;
    esac
}

install_mpv() {
    local sudo=""
    command -v mpv >/dev/null 2>&1 && return
    [ "$(id -u)" -eq 0 ] || sudo="sudo"
    if command -v apt-get >/dev/null 2>&1; then
        say "Installing mpv (apt)"
        $sudo apt-get update -qq && $sudo apt-get install -y mpv
    elif command -v dnf >/dev/null 2>&1; then
        say "Installing mpv (dnf)"
        $sudo dnf install -y mpv
    elif command -v pacman >/dev/null 2>&1; then
        say "Installing mpv (pacman)"
        $sudo pacman -S --needed --noconfirm mpv
    elif command -v zypper >/dev/null 2>&1; then
        say "Installing mpv (zypper)"
        $sudo zypper --non-interactive install mpv
    else
        die "No supported package manager found. Install mpv yourself, then run this script again."
    fi
}

# NixOS has none of the package managers above; the flake brings mpv and fzf.
install_with_nix() {
    local nix=(nix --extra-experimental-features "nix-command flakes") flake="github:$REPO" sub=install
    case "$(command -v aniworld-cli || true)" in
        /run/current-system/* | /etc/profiles/*)
            say "aniworld-cli comes from your NixOS configuration. Update it there: nix flake update aniworld-cli, then rebuild."
            return ;;
    esac
    # Not grep -q: it quits at the first match, and under pipefail the SIGPIPE
    # that nix then gets would count as "not installed".
    if "${nix[@]}" profile list 2>/dev/null | grep "Original flake URL: *$flake\$" >/dev/null; then
        say "Updating aniworld-cli (nix profile)"
        "${nix[@]}" profile upgrade aniworld-cli
    else
        "${nix[@]}" profile add --help >/dev/null 2>&1 && sub=add
        say "Installing aniworld-cli (nix profile)"
        "${nix[@]}" profile "$sub" "$flake"
    fi
    say "Done: $(aniworld-cli --version). Start it with: aniworld-cli"
}

main() {
    [ "$(uname -s)" = "Linux" ] || die "This installer is for Linux. See the README for other systems."
    if [ -e /etc/NIXOS ]; then
        install_with_nix
        return
    fi
    command -v curl >/dev/null 2>&1 || die "curl is required."

    local arch asset code tag version
    arch=$(release_arch)
    install_mpv
    command -v mpv >/dev/null 2>&1 || die "mpv is still missing after the install step."

    # /releases/latest redirects to /releases/tag/<tag>; no API call, no rate limit.
    tag=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$RELEASES/latest")
    tag=${tag##*/}
    case "$tag" in v[0-9]*) ;; *) die "Could not find the latest release." ;; esac
    version=${tag#v}
    asset="aniworld-cli-linux-$arch.tar.gz"

    say "Installing aniworld-cli $version into $APP_DIR"
    mkdir -p "$APP_DIR" "$BIN_DIR"
    # Unpack next to the install, so the mv below is a rename: a running
    # aniworld-cli (it runs this script to update itself) keeps its old file.
    # tmp is not local: the EXIT trap runs after main has returned.
    tmp=$(mktemp -d "$APP_DIR/.install.XXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    code=$(curl -sSL -o "$tmp/$asset" -w '%{http_code}' "$RELEASES/download/$tag/$asset") || true
    [ "$code" != 404 ] || die "Release $tag has no Linux build yet, try again in a few minutes."
    [ "$code" = 200 ] || die "Could not download $asset (HTTP $code)."
    curl -fsSL -o "$tmp/SHA256SUMS" "$RELEASES/download/$tag/SHA256SUMS"
    (cd "$tmp" && sha256sum --check --ignore-missing --quiet SHA256SUMS) ||
        die "Checksum mismatch for $asset. Nothing was changed; try again later."
    mkdir "$tmp/files"
    tar -xzf "$tmp/$asset" -C "$tmp/files"
    mv -f "$tmp/files/"* "$APP_DIR/"

    ln -sf "$APP_DIR/aniworld-cli" "$BIN_DIR/aniworld-cli"
    version=$("$BIN_DIR/aniworld-cli" --version)
    # Left over from the Python version, which lived in a venv here.
    rm -rf "$APP_DIR/venv"
    say "Done: $version"

    case ":$PATH:" in
        *":$BIN_DIR:"*) say "Start it with: aniworld-cli" ;;
        # Most distros put ~/.local/bin on PATH at login once it exists.
        *) say "Log out and back in, then start it with: aniworld-cli (still not found? add $BIN_DIR to your PATH)" ;;
    esac
}

# Everything runs from main, so a half-downloaded script does nothing.
main "$@"
