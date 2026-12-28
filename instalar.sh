#!/bin/sh
set -eu
cd "$(dirname "$0")"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
install -Dm755 nitroarch "$HOME/.local/bin/nitroarch"
mkdir -p "$apps"
cat > "$apps/nitroarch.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=NitroArch Ultra Lite
Exec="$HOME/.local/bin/nitroarch" %f
Icon=package-x-generic
Categories=Utility;Archiving;
MimeType=application/zip;application/x-tar;application/gzip;application/x-7z-compressed;application/vnd.rar;
Terminal=false
ENTRY
install -m755 nitroarch-plus nitro-dialog "$HOME/.local/bin/"
