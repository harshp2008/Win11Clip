#!/bin/bash
# Developer helper: copies the bridge extension's extension.js over the system-wide copy and
# turns the extension off and on. Run from the repository root (the source path is relative).
# Known bug B26: it copies to /usr/share/..., which is not always the copy GNOME Shell loads.
sudo cp extensions/win11-clipboard-bridge@harshp2008.github.com/extension.js /usr/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com/extension.js
gnome-extensions disable win11-clipboard-bridge@harshp2008.github.com
gnome-extensions enable win11-clipboard-bridge@harshp2008.github.com
echo "Extension deployed and cycled."
