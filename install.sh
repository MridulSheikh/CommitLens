#!/bin/sh
set -eu

REPOSITORY=${LRA_GITHUB_REPOSITORY:-}
if [ -z "$REPOSITORY" ]; then
    SCRIPT_DIR=$(CDPATH= cd -P "$(dirname "$0")" && pwd)
    REMOTE_URL=$(git -C "$SCRIPT_DIR" remote get-url origin 2>/dev/null || true)
    case "$REMOTE_URL" in
        https://github.com/*) REPOSITORY=${REMOTE_URL#https://github.com/} ;;
        ssh://git@github.com/*) REPOSITORY=${REMOTE_URL#ssh://git@github.com/} ;;
        git@github.com:*) REPOSITORY=${REMOTE_URL#git@github.com:} ;;
    esac
    REPOSITORY=${REPOSITORY%.git}
fi
if [ -z "$REPOSITORY" ]; then
    REPOSITORY=MridulSheikh/CommitLens
fi

if ! printf '%s\n' "$REPOSITORY" | grep -Eq '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$'; then
    printf '%s\n' 'Error: GitHub repository is unknown.' \
        'Set LRA_GITHUB_REPOSITORY to owner/repo, or use the official CommitLens repository.' >&2
    exit 1
fi

case "$(uname -s)/$(uname -m)" in
    Linux/x86_64|Linux/amd64) ASSET=lra-linux-x86_64 ;;
    Linux/aarch64|Linux/arm64) ASSET=lra-linux-aarch64 ;;
    Darwin/x86_64|Darwin/amd64) ASSET=lra-macos-x86_64 ;;
    Darwin/arm64|Darwin/aarch64) ASSET=lra-macos-aarch64 ;;
    *)
        printf 'Error: Unsupported platform: %s/%s\n' "$(uname -s)" "$(uname -m)" >&2
        exit 1
        ;;
esac

if command -v curl >/dev/null 2>&1; then
    DOWNLOAD_TOOL=curl
elif command -v wget >/dev/null 2>&1; then
    DOWNLOAD_TOOL=wget
else
    printf '%s\n' 'Error: Install curl or wget to download CommitLens.' >&2
    exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
    CHECKSUM_TOOL=sha256sum
elif command -v shasum >/dev/null 2>&1; then
    CHECKSUM_TOOL='shasum -a 256'
else
    printf '%s\n' 'Error: A SHA-256 utility (sha256sum or shasum) is required.' >&2
    exit 1
fi

VERSION=${LRA_VERSION:-latest}
if [ "$VERSION" = latest ]; then
    RELEASE_URL="https://github.com/$REPOSITORY/releases/latest/download"
else
    RELEASE_URL="https://github.com/$REPOSITORY/releases/download/$VERSION"
fi

TEMP_DIR=$(mktemp -d)
trap 'rm -rf "$TEMP_DIR"' EXIT HUP INT TERM
ARCHIVE="$ASSET.tar.gz"

download() {
    URL=$1
    DESTINATION=$2
    if [ "$DOWNLOAD_TOOL" = curl ]; then
        curl -fsSL "$URL" -o "$DESTINATION"
    else
        wget -q "$URL" -O "$DESTINATION"
    fi
}

printf 'Downloading %s from %s\n' "$ASSET" "$REPOSITORY"
download "$RELEASE_URL/$ARCHIVE" "$TEMP_DIR/$ARCHIVE"
download "$RELEASE_URL/$ARCHIVE.sha256" "$TEMP_DIR/$ARCHIVE.sha256"

EXPECTED_CHECKSUM=$(awk 'NR == 1 { print $1 }' "$TEMP_DIR/$ARCHIVE.sha256")
ACTUAL_CHECKSUM=$($CHECKSUM_TOOL "$TEMP_DIR/$ARCHIVE" | awk 'NR == 1 { print $1 }')
if [ -z "$EXPECTED_CHECKSUM" ] || [ "$EXPECTED_CHECKSUM" != "$ACTUAL_CHECKSUM" ]; then
    printf '%s\n' 'Error: Downloaded release checksum does not match.' >&2
    exit 1
fi

tar -xzf "$TEMP_DIR/$ARCHIVE" -C "$TEMP_DIR" lra
if [ ! -f "$TEMP_DIR/lra" ]; then
    printf '%s\n' 'Error: Release archive does not contain the lra executable.' >&2
    exit 1
fi

INSTALL_DIR="$HOME/.local/bin"
mkdir -p "$INSTALL_DIR"
cp "$TEMP_DIR/lra" "$INSTALL_DIR/lra"
chmod 755 "$INSTALL_DIR/lra"

PATH_SETUP='case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) export PATH="$HOME/.local/bin:$PATH" ;; esac'
for SHELL_CONFIG in "$HOME/.profile" "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.zprofile" "$HOME/.zshrc"; do
    if [ ! -f "$SHELL_CONFIG" ]; then
        : > "$SHELL_CONFIG"
    fi
    if ! grep -F "$PATH_SETUP" "$SHELL_CONFIG" >/dev/null 2>&1; then
        printf '\n# CommitLens CLI\n%s\n' "$PATH_SETUP" >> "$SHELL_CONFIG"
    fi
done

printf 'Installed CommitLens (lra) to %s/lra. Open a new terminal or reload your shell configuration.\n' "$INSTALL_DIR"