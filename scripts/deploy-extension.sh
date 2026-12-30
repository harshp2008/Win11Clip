#!/usr/bin/env bash
# Developer helper: copies the bridge extension in this repository over the copy GNOME Shell
# loads, and turns the extension off and on.
#
#   scripts/deploy-extension.sh
#
# GNOME Shell loads the user's copy (~/.local/share/gnome-shell/extensions, where install.sh puts
# it) before the system one (/usr/share, from the .deb, the .rpm and `make install`), so the user
# copy is the one written when there is one. With no copy anywhere it installs a user copy.
# WIN11CLIP_SYSROOT is put in front of /usr, as in install.sh; the test uses it.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
uuid=win11-clipboard-bridge@harshp2008.github.com
src="$repo/extensions/$uuid"
user_copy="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"
system_copy="${WIN11CLIP_SYSROOT:-}/usr/share/gnome-shell/extensions/$uuid"

if [[ -d "$user_copy" || ! -d "$system_copy" ]]; then
  target="$user_copy"
  as_root=()
else
  target="$system_copy"
  as_root=(sudo)
fi

"${as_root[@]}" mkdir -p "$target"
"${as_root[@]}" install -m 644 "$src/metadata.json" "$src/extension.js" "$target/"
gnome-extensions disable "$uuid" || true
gnome-extensions enable "$uuid"

echo "Copied to $target"
echo "GNOME Shell keeps an extension's code until it restarts: log out and in to run the new code."
