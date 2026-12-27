#!/usr/bin/env bash
set -euo pipefail

echo "==> Removing Blade Control..."
pkill -f '/.local/bin/blade-ctl' 2>/dev/null || true

rm -f "$HOME/.local/bin/blade-ctl"
rm -f "$HOME/.local/share/applications/blade-ctl.desktop"
rm -f "$HOME/.local/share/icons/hicolor/64x64/apps/blade-ctl.png"
rm -f "$HOME/.config/autostart/blade-ctl.desktop"

sudo rm -f /etc/udev/rules.d/99-blade-ctl.rules
sudo rm -f /usr/local/bin/blade-ctl-gpu
sudo rm -f /etc/sudoers.d/blade-ctl-gpu
sudo udevadm control --reload-rules || true

echo "Removed cleanly. (Saved settings remain in ~/.config/blade-ctl/config.json if you reinstall later.)"
