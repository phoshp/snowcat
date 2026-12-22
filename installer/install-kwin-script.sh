#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
SRC_DIR="$REPO_DIR/kwin-script/snowcat"

if command -v kpackagetool6 >/dev/null 2>&1; then
    kpackagetool6 --type=KWin/Script -u "$SRC_DIR" 2>/dev/null \
        || kpackagetool6 --type=KWin/Script -i "$SRC_DIR"
    if command -v kwriteconfig6 >/dev/null 2>&1; then
        kwriteconfig6 --file kwinrc --group Plugins --key snowcatEnabled true
    fi
    if command -v qdbus6 >/dev/null 2>&1; then
        qdbus6 org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
    elif command -v qdbus >/dev/null 2>&1; then
        qdbus org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
    fi
    echo "Installed and enabled SnowCat KWin script for KDE Plasma 6."
else
    DEST_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/kwin/scripts/snowcat"
    mkdir -p "$DEST_DIR"
    cp -rf "$SRC_DIR/"* "$DEST_DIR/"
    echo "Copied SnowCat KWin script to: $DEST_DIR"
    echo "Enable 'SnowCat Window Bridge' in System Settings -> Window Management -> KWin Scripts."
fi
