#!/usr/bin/env bash
# Downloads the interface fonts from the official Google Fonts repository, so that
# the app serves them itself instead of waiting for Google when it starts.
#
# To upgrade, change COMMIT and replace the checksums below. The fonts are used
# unmodified under the SIL Open Font License, which is installed next to them.
set -euo pipefail

COMMIT="d50d12f162efc7bde4ce60f64b03949c56c9f317"
BASE_URL="https://raw.githubusercontent.com/google/fonts/$COMMIT/ofl"

# SHA-256, installed name, path in the repository
FILES="
780bcf65509d72a35ec114b57bcbe220dc6b77d8ea2e9b25e294be3c570c5025 IBMPlexMono-Light.ttf ibmplexmono/IBMPlexMono-Light.ttf
6a3412f058c7d8dfd9170c41e85ade48e5156ecb89356110ca57a0a27734af46 IBMPlexMono-Regular.ttf ibmplexmono/IBMPlexMono-Regular.ttf
a9b4c49bb299e05b5f6c481e7fb5e78943d2793249a0c8874ab574a2d1ea6755 IBMPlexMono-Medium.ttf ibmplexmono/IBMPlexMono-Medium.ttf
7e6b2818edbd8f6a01ae80641cc8f16a51080d08fb4e532be3a0b6f74adb07da IBMPlexMono-OFL.txt ibmplexmono/OFL.txt
f42db2dd16e642258e35782916eceb1dcdbea06fb958d77ad71dc5963587e8fd Orbitron-Variable.ttf orbitron/Orbitron%5Bwght%5D.ttf
ab609b0e110d622435ff337cdf233288556e011bbf9bd0550be98846c0630819 Orbitron-OFL.txt orbitron/OFL.txt
9ceab1f87414829af259c0f537573ae03ef7dd3147c0b27a36a1a0beb6732677 ShareTechMono-Regular.ttf sharetechmono/ShareTechMono-Regular.ttf
9d96f445b6e9c701428811d0177f894874f8d6f07ecc30d568c506542368f3ff ShareTechMono-OFL.txt sharetechmono/OFL.txt
"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TARGET="$ROOT_DIR/frontend/app/vendor/fonts"

# macOS provides shasum instead of sha256sum.
checksum() {
    if command -v sha256sum > /dev/null; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

is_installed() {
    local expected name path
    while read -r expected name path; do
        [ -n "$expected" ] || continue
        [ -f "$TARGET/$name" ] || return 1
        [ "$(checksum "$TARGET/$name")" = "$expected" ] || return 1
    done <<< "$FILES"
}

if is_installed; then
    echo "Fonts are already installed."
    exit 0
fi

echo "Downloading fonts..."
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT
STAGE="$WORK_DIR/fonts"
mkdir "$STAGE"

# Fetch and check everything first, so a failure leaves an existing copy untouched.
while read -r expected name path; do
    [ -n "$expected" ] || continue
    if ! curl -fsSL --retry 3 --connect-timeout 20 -o "$STAGE/$name" "$BASE_URL/$path"; then
        echo "❌ Could not download $BASE_URL/$path" >&2
        echo "   Check your connection, then run tools/fetch_fonts.sh again." >&2
        exit 1
    fi
    actual="$(checksum "$STAGE/$name")"
    if [ "$actual" != "$expected" ]; then
        echo "❌ Checksum mismatch for $name, nothing was installed." >&2
        echo "   expected $expected" >&2
        echo "   received $actual" >&2
        exit 1
    fi
done <<< "$FILES"

rm -rf "$TARGET"
mkdir -p "$(dirname "$TARGET")"
cp -R "$STAGE" "$TARGET"

echo "Done!"
