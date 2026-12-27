#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/64x64/apps"

echo "=== Blade Control (Linux / Hyprland) Installer ==="

# 1) Build release binary if not already built (or if --build passed)
if [[ ! -f "$PROJECT_DIR/target/release/blade-ctl" || "${1:-}" == "--build" ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo/rust not found. Install rustup or pacman -S rust." >&2
    exit 1
  fi
  echo "==> Building release binary..."
  (cd "$PROJECT_DIR" && cargo build --release)
fi

# 2) Install binary, icon, and .desktop launcher
echo "==> Installing binary to $BIN_DIR/blade-ctl..."
install -Dm755 "$PROJECT_DIR/target/release/blade-ctl" "$BIN_DIR/blade-ctl"

if [[ -f "$PROJECT_DIR/assets/blade-ctl.png" ]]; then
  install -Dm644 "$PROJECT_DIR/assets/blade-ctl.png" "$ICON_DIR/blade-ctl.png"
fi

mkdir -p "$APP_DIR"
cat > "$APP_DIR/blade-ctl.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Blade Control
GenericName=Razer Blade 15 Controller
Comment=Performance modes, fan RPM, 0W dGPU Eco toggle, 60/240Hz, and Chroma Studio
Exec=$BIN_DIR/blade-ctl
Icon=blade-ctl
Terminal=false
Categories=Utility;System;HardwareSettings;
Keywords=razer;blade;fan;chroma;rgb;gpu;eco;performance;
StartupWMClass=blade-ctl
EOF
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" 2>/dev/null || true

# 3) Install udev rule for non-root Razer USB HID access (VID 1532, PID 029E)
echo "==> Installing udev rule for Razer Blade 15 (1532:029e)..."
sudo install -Dm644 "$SCRIPT_DIR/99-blade-ctl.rules" /etc/udev/rules.d/99-blade-ctl.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hidraw --action=change
sudo udevadm settle

# Ensure current user is in the `input` group (for hidraw & evdev Fn/Reactive/Ripple)
if ! id -nG "$USER" | grep -qw input; then
  echo "==> Adding $USER to the 'input' group (re-login required to take effect)..."
  sudo usermod -aG input "$USER"
fi

# 4) Install passwordless 0W dGPU toggle helper (/usr/local/bin/blade-ctl-gpu)
echo "==> Installing 0W dGPU toggle helper (/usr/local/bin/blade-ctl-gpu)..."
sudo install -Dm755 "$SCRIPT_DIR/blade-ctl-gpu" /usr/local/bin/blade-ctl-gpu
TMP_SUDOERS="$(mktemp)"
echo "%wheel ALL=(root) NOPASSWD: /usr/local/bin/blade-ctl-gpu" > "$TMP_SUDOERS"
if sudo visudo -cf "$TMP_SUDOERS" >/dev/null 2>&1; then
  sudo install -Dm440 "$TMP_SUDOERS" /etc/sudoers.d/blade-ctl-gpu
fi
rm -f "$TMP_SUDOERS"

# 5) Optional Hyprland Lua (illogical-impulse) window rule & autostart integration
HYPR_RULES="$HOME/.config/hypr/custom/rules.lua"
HYPR_EXECS="$HOME/.config/hypr/custom/execs.lua"

if [[ -f "$HYPR_RULES" ]] && ! grep -q "blade-ctl" "$HYPR_RULES"; then
  echo "==> Adding compact right-side floating window rules to $HYPR_RULES..."
  cat >> "$HYPR_RULES" <<'EOF'

-- Blade Control: compact right-side floating panel
hl.window_rule({ match = { class = "^(blade-ctl)$" }, float = true })
hl.window_rule({ match = { class = "^(blade-ctl)$" }, size = { "420", "645" } })
hl.window_rule({ match = { class = "^(blade-ctl)$" }, move = { "(monitor_w-window_w-10)", "54" } })
EOF
fi

if [[ -f "$HYPR_EXECS" ]] && ! grep -q "blade-ctl" "$HYPR_EXECS"; then
  echo "==> Adding tray autostart to $HYPR_EXECS..."
  cat >> "$HYPR_EXECS" <<'EOF'

hl.on("hyprland.start", function ()
    hl.exec_cmd("$HOME/.local/bin/blade-ctl --minimized")
end)
EOF
fi

if command -v hyprctl >/dev/null 2>&1 && [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]]; then
  hyprctl reload config-only >/dev/null 2>&1 || true
fi

echo ""
echo "Installation complete!"
echo "  Launch from your app menu ('Blade Control') or run: $BIN_DIR/blade-ctl"
echo "  (If your Hyprland uses classic hyprland.conf instead of Lua, see README.md for windowrulev2/exec-once lines.)"
