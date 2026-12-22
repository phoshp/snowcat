#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
UUID="snowcat@snowcat.dev"
SRC_DIR="$REPO_DIR/gnome-extension/$UUID"
DEST_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$UUID"

mkdir -p "$DEST_DIR"
cp -f "$SRC_DIR/metadata.json" "$DEST_DIR/metadata.json"
cp -f "$SRC_DIR/extension.js" "$DEST_DIR/extension.js"

echo "Installed GNOME Shell extension to: $DEST_DIR"

if command -v gnome-extensions >/dev/null 2>&1; then
    if gnome-extensions enable "$UUID" 2>/dev/null; then
        echo "Enabled extension: $UUID"
    else
        echo "Note: GNOME Shell on Wayland only discovers newly installed extensions after logging out and back in."
        echo "After logging back in, run: gnome-extensions enable $UUID"
    fi
else
    echo "Log out and back in, then enable '$UUID' in GNOME Extensions."
fi
