#!/usr/bin/env bash
# Downloads KaTeX, which typesets the formulas in lessons, from its official
# GitHub release. No package manager is involved.
#
# To upgrade, change both values below. The checksum is the SHA-256 digest that
# GitHub lists for katex.tar.gz at https://github.com/KaTeX/KaTeX/releases
set -euo pipefail

VERSION="0.19.1"
SHA256="751e29ffb0c5bc184f08692a0aa905ff86a59ced07f635a27e72a7b7bc53036c"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TARGET="$ROOT_DIR/frontend/app/vendor/katex"
STAMP="$TARGET/.installed"

# The stamp is written last, so it only exists after a complete installation.
if [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$SHA256" ]; then
    echo "KaTeX $VERSION is already installed."
    exit 0
fi

echo "Downloading KaTeX $VERSION..."
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT
ARCHIVE="$WORK_DIR/katex.tar.gz"

download() {
    if ! curl -fsSL --retry 3 --connect-timeout 20 -o "$2" "$1"; then
        echo "❌ Could not download $1" >&2
        echo "   Check your connection, then run tools/fetch_katex.sh again." >&2
        exit 1
    fi
}

download "https://github.com/KaTeX/KaTeX/releases/download/v$VERSION/katex.tar.gz" "$ARCHIVE"

# macOS provides shasum instead of sha256sum.
if command -v sha256sum > /dev/null; then
    ACTUAL="$(sha256sum "$ARCHIVE" | cut -d ' ' -f 1)"
else
    ACTUAL="$(shasum -a 256 "$ARCHIVE" | cut -d ' ' -f 1)"
fi
if [ "$ACTUAL" != "$SHA256" ]; then
    echo "❌ KaTeX checksum mismatch, nothing was installed." >&2
    echo "   expected $SHA256" >&2
    echo "   received $ACTUAL" >&2
    exit 1
fi

# Assemble everything first, so a failure leaves an existing copy untouched.
STAGE="$WORK_DIR/stage"
mkdir -p "$STAGE/fonts"
tar -xzf "$ARCHIVE" -C "$WORK_DIR"
cp "$WORK_DIR/katex/katex.min.js" "$WORK_DIR/katex/katex.min.css" \
   "$WORK_DIR/katex/contrib/auto-render.min.js" "$STAGE/"
cp "$WORK_DIR"/katex/fonts/*.woff2 "$STAGE/fonts/"
download "https://raw.githubusercontent.com/KaTeX/KaTeX/v$VERSION/LICENSE" "$STAGE/LICENSE"

rm -rf "$TARGET"
mkdir -p "$(dirname "$TARGET")"
cp -R "$STAGE" "$TARGET"
echo "$SHA256" > "$STAMP"

echo "Done!"
