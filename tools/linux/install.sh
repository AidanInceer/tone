#!/bin/sh
# Installs Tone for this user only: the program, its icon and its place in the app menu.
set -e
cd "$(dirname "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/256x256/apps"
# A new file, so that this also works while Tone is open.
cp tone "$HOME/.local/bin/tone.new"
chmod +x "$HOME/.local/bin/tone.new"
mv -f "$HOME/.local/bin/tone.new" "$HOME/.local/bin/tone"
cp tone.png "$data/icons/hicolor/256x256/apps/tone.png"
sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/tone\"|" tone.desktop > "$data/applications/tone.desktop"
echo "Tone is installed. Start it from the app menu, or run $HOME/.local/bin/tone"
