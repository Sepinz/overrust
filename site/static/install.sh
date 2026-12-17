#!/bin/sh
# Installs the OverRust compiler (overrust) from a GitHub release.
#
#   curl -fsSL https://sepinz.github.io/overrust/install.sh | sh
#
# Environment:
#   OVERRUST_VERSION         release tag, such as v1.0.0-rc.4 (default: the newest)
#   OVERRUST_HOME            install folder (default: ~/.overrust); the binary goes in bin/
#   OVERRUST_NO_MODIFY_PATH  set to 1 to leave PATH and shell profiles alone
#
# The archive is checked against the release's SHA256SUMS.txt before
# anything is installed.

set -eu

REPO="Sepinz/overrust"
API="${OVERRUST_API:-https://api.github.com/repos/$REPO}"
DOWNLOADS="${OVERRUST_DOWNLOADS:-https://github.com/$REPO/releases/download}"
HOME_DIR="${OVERRUST_HOME:-$HOME/.overrust}"

say() { printf 'overrust: %s\n' "$1"; }
fail() { printf 'overrust: error: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "this script needs \`$1\`"; }

# The install folder goes into shell profiles inside double quotes: it must
# be absolute and hold nothing a shell would expand there.
case "$HOME_DIR" in
    /*) ;;
    *) HOME_DIR="$(pwd)/$HOME_DIR" ;;
esac
case "$HOME_DIR" in
    *'"'* | *'$'* | *'`'* | *'\'* | *'
'*) fail "OVERRUST_HOME must not contain quotes, \$, backquotes, backslashes or line breaks" ;;
esac
BIN_DIR="$HOME_DIR/bin"

# GitHub serves everything over https; plain http only for a test server
# named by OVERRUST_API or OVERRUST_DOWNLOADS.
PROTO='=https'
[ -z "${OVERRUST_API:-}${OVERRUST_DOWNLOADS:-}" ] || PROTO='=https,http'

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl --proto "$PROTO" --proto-redir "$PROTO" -fsSL "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        if [ "$PROTO" = '=https' ]; then
            wget -q --https-only "$1" -O "$2"
        else
            wget -q "$1" -O "$2"
        fi
    else
        fail "this script needs curl or wget"
    fi
}

target() {
    if [ -n "${OVERRUST_TARGET:-}" ]; then
        echo "$OVERRUST_TARGET"
        return
    fi
    os=$(uname -s)
    arch=$(uname -m)
    case "$os/$arch" in
        Linux/x86_64 | Linux/amd64) echo x86_64-unknown-linux-gnu ;;
        Darwin/arm64 | Darwin/aarch64) echo aarch64-apple-darwin ;;
        Darwin/x86_64) echo x86_64-apple-darwin ;;
        MINGW* | MSYS* | CYGWIN*) fail "on Windows, run in PowerShell: irm https://sepinz.github.io/overrust/install.ps1 | iex" ;;
        *) fail "no prebuilt binary for $os on $arch; build from source: cargo install --git https://github.com/$REPO overrust-cli" ;;
    esac
}

latest() {
    # Every release so far is a pre-release, which /releases/latest skips:
    # take the newest release that is not a draft.
    # In each release, GitHub lists "tag_name" before "draft".
    fetch "$API/releases?per_page=20" "$tmp/releases.json"
    tr ',' '\n' <"$tmp/releases.json" | awk -F'"' '
        /"tag_name"[[:space:]]*:/ { tag = $4 }
        /"draft"[[:space:]]*:[[:space:]]*false/ { if (tag != "") { print tag; exit } }'
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        fail "this script needs sha256sum or shasum to check the download"
    fi
}

add_to_path() {
    line="export PATH=\"$BIN_DIR:\$PATH\" # overrust"
    case ":$PATH:" in *":$BIN_DIR:"*) return ;; esac
    if [ "${OVERRUST_NO_MODIFY_PATH:-0}" = 1 ]; then
        say "add $BIN_DIR to your PATH to run overrust"
        return
    fi
    changed=""
    # .profile: login shells of sh, dash and bash without a .bash_profile.
    # .bash_profile (bash login shells that have one, as on macOS) and
    # .bashrc: when they exist. .zshrc: when it exists or zsh is the login
    # shell, since zsh never reads .profile.
    shell="$(basename "${SHELL:-sh}")"
    for rc in "$HOME/.profile" "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.zshrc"; do
        case "$rc" in
            */.profile) ;;
            */.zshrc) [ -f "$rc" ] || [ "$shell" = zsh ] || continue ;;
            *) [ -f "$rc" ] || continue ;;
        esac
        if ! grep -qs '# overrust$' "$rc"; then
            printf '\n%s\n' "$line" >>"$rc"
            changed="$changed $rc"
        fi
    done
    # fish: a universal path entry, which fish keeps.
    if command -v fish >/dev/null 2>&1 && fish -c "fish_add_path -- '$BIN_DIR'" >/dev/null 2>&1; then
        changed="$changed fish"
    fi
    if [ -n "$changed" ]; then
        say "added $BIN_DIR to PATH in$changed"
        say "open a new terminal (or run: export PATH=\"$BIN_DIR:\$PATH\") to use overrust"
    else
        say "$BIN_DIR is already on PATH in your shell profiles; open a new terminal to use overrust"
    fi
}

main() {
    need uname
    need tar
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT INT TERM
    triple=$(target)
    version="${OVERRUST_VERSION:-}"
    [ -n "$version" ] || version=$(latest)
    [ -n "$version" ] || fail "could not find a release of $REPO"
    name="overrust-$version-$triple"
    say "installing OverRust $version ($triple) into $BIN_DIR"
    fetch "$DOWNLOADS/$version/$name.tar.gz" "$tmp/$name.tar.gz" || fail "no download for $triple in $version"
    fetch "$DOWNLOADS/$version/SHA256SUMS.txt" "$tmp/SHA256SUMS.txt" || fail "$version has no SHA256SUMS.txt"
    expected=$(grep " \*\{0,1\}$name.tar.gz\$" "$tmp/SHA256SUMS.txt" | cut -d ' ' -f 1)
    [ -n "$expected" ] || fail "SHA256SUMS.txt has no line for $name.tar.gz"
    actual=$(sha256 "$tmp/$name.tar.gz")
    [ "$expected" = "$actual" ] || fail "checksum mismatch for $name.tar.gz (expected $expected, got $actual)"
    tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
    [ -f "$tmp/$name/overrust" ] || fail "the archive has no overrust binary"
    mkdir -p "$BIN_DIR"
    # Replace, do not overwrite in place: a running overrust keeps working.
    cp "$tmp/$name/overrust" "$BIN_DIR/overrust.new"
    chmod 755 "$BIN_DIR/overrust.new"
    mv -f "$BIN_DIR/overrust.new" "$BIN_DIR/overrust"
    say "installed $("$BIN_DIR/overrust" --version 2>/dev/null || echo "$BIN_DIR/overrust")"
    add_to_path
}

main "$@"
