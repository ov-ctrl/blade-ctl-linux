# Blade Control for Linux (`blade-ctl-linux`)

[![CI](https://github.com/ov-ctrl/blade-ctl-linux/actions/workflows/ci.yml/badge.svg)](https://github.com/ov-ctrl/blade-ctl-linux/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ov-ctrl/blade-ctl-linux)](https://github.com/ov-ctrl/blade-ctl-linux/releases/latest)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

Native, **0.00% idle CPU** Rust hardware & Chroma RGB controller for the **Razer Blade 15 (2023) — `RZ09-0485`** (`VID 0x1532`, `PID 0x029E`) on **Arch Linux + Hyprland (Wayland)**, ported 1:1 from [ov-ctrl/blade-ctl](https://github.com/ov-ctrl/blade-ctl) with live **Material You / Matugen (`illogical-impulse` / Quickshell)** theming and a **0 W dGPU Eco toggle**.

---

## Features

### 1. Performance Modes, Boost & Fast Fan Control
- **Performance Modes (`0x0D 0x02`):** `Silent`, `Balanced`, and `Custom` on AC; `Silent` and `Balanced` unlocked on Battery (DC).
- **Custom Mode Controls (`0x0D 0x07` / `0x07 0x0F`):** CPU Boost (`Low / Medium / High / Boost`), GPU Boost (`Low / Medium / High`), and Fan Profile (`Auto Curve` / `Max Fan Speed`).
- **Manual Fan RPM (`3400–5200 RPM`):** Live RPM slider with automatic 1.3s EC kick-start pulse for rapid spin-up, plus live CPU & GPU fan RPM telemetry (`0x0D 0x88`).
- **OS Power Profile Sync:** Automatically syncs with `power-profiles-daemon` (`powerprofilesctl`: `power-saver` / `balanced` / `performance`).
- **Sleep, Lid & AC/DC Recovery:** Event-driven `systemd-logind` (`PrepareForSleep`) and `UPower` (`OnBattery` / `LidIsClosed`) monitors automatically reconnect USB HID and re-apply settings across sleep, hibernate, and AC hot-plug.

### 2. True 0 W Discrete GPU Toggle (`Eco / Standard`)
- **Eco (`dGPU Off — 0W`):** Unbinds and removes the NVIDIA RTX 4070 (`01:00.0`) + HDMI audio (`01:00.1`) from PCI and puts the PCIe root port into **`D3cold` (0.00 W)** so nothing (`nouveau`, browsers, Electron) can wake it up.
- **Standard (`Hybrid`):** Rescans PCI to bring the RTX 4070 back online immediately without rebooting.
- **Safety Guard:** Refuses to power off the dGPU if an external HDMI monitor is currently connected to it.

### 3. Chroma Studio & All 12 Quick Effects (0% Idle CPU)
- **Hardware-Native `Static` & `Off`:** Zero CPU and zero USB packets/sec at rest.
- **All 12 Quick Effects:** `Static`, `Breathing` (1-color / 2-color / Random), `Spectrum`, `Wave` (Left / Right), `Starlight` (1-color / 2-color / Random), `Fire`, `Wheel`, `Tidal`, `Off`.
- **`Reactive` & `Ripple`:** Driven directly by Linux `evdev` (`/dev/input/event*`).
- **`Audio Meter`:** Driven by PipeWire/PulseAudio (`parec -d @DEFAULT_MONITOR@`), parked at 0% CPU when inactive.
- **`Ambient Awareness`:** Driven by Wayland `grim` screen sampling, parked at 0% CPU when inactive.
- **Chroma Studio:** Full 80-key per-key RGB & multi-layer editor with 5 built-in presets.
- **Lid Logo & Display-Off Auto-Blackout:** Independent `Logo (AC)` / `Logo (Batt)` modes (`Off / Static / Breathing`) and automatic blackout on Hyprland DPMS off / lid close.

### 4. Internal Display `60 ↔ 240 Hz`, Native `Fn` Hotkeys, Tray & Dotfiles Theme
- **Built-in `eDP-*` Refresh Rate:** Switches strictly the internal laptop panel (`60 Hz ↔ 240 Hz`) preserving resolution, position, and scale — supports both **Hyprland 0.57+ Lua** (`hyprctl eval`) and **classic `hyprland.conf`** (`hyprctl keyword`). External monitors are never touched.
- **Native `Fn` Hotkeys (24/7 in Tray):** `Fn + P` (Performance Mode), `Fn + R` (60/240 Hz), `Fn + T` (Hyprland Touchpad toggle), `Fn + F10/F11` (Keyboard Brightness), plus `Multimedia (No Fn)` F-row mode (`wpctl`, `playerctl`, `brightnessctl`).
- **Live Dotfiles Theme & OSD:** Automatically reads your live Matugen Material You palette from `~/.local/state/quickshell/user/generated/colors.json` (with dark fallback), and sends replacing OSD notifications via `notify-send` (`x-canonical-private-synchronous`) so Quickshell `ii` / swaync / dunst / mako renders them natively.
- **0.00% Idle CPU Tray Daemon:** Native D-Bus StatusNotifierItem (`ksni`) tray with left-click open/close toggle; closing via `Super+Q` or `✕` cleanly hands off to a headless `--minimized` daemon (zero OpenGL / Wayland surface in tray).

---

## Requirements (Arch Linux)

```bash
sudo pacman -S --needed rust hidapi libnotify brightnessctl power-profiles-daemon grim pipewire-pulse
```

Optional: `playerctl` (for media keys in `Multimedia (No Fn)` mode).

---

## Quick Install (1 Command)

```bash
git clone https://github.com/ov-ctrl/blade-ctl-linux.git
cd blade-ctl-linux
chmod +x install/setup.sh install/uninstall.sh install/blade-ctl-gpu
./install/setup.sh
```

What `install/setup.sh` does:
1. Builds `blade-ctl` in release mode (`cargo build --release`) and installs it to `~/.local/bin/blade-ctl`.
2. Installs the desktop launcher (`~/.local/share/applications/blade-ctl.desktop`) and app icon (`~/.local/share/icons/hicolor/64x64/apps/blade-ctl.png`).
3. Installs the `udev` rule (`/etc/udev/rules.d/99-blade-ctl.rules`) for non-root Razer USB HID access (`1532:029e`) and ensures your user is in the `input` group.
4. Installs `/usr/local/bin/blade-ctl-gpu` + `/etc/sudoers.d/blade-ctl-gpu` for passwordless 1-click 0 W dGPU switching.
5. If `~/.config/hypr/custom/rules.lua` and `execs.lua` (`illogical-impulse` / Hyprland Lua) exist, automatically adds the compact right-side floating window rule and tray autostart.

---

## Classic `hyprland.conf` Configuration

If you use standard `hyprland.conf` instead of Hyprland Lua (`illogical-impulse`), add these lines to your `hyprland.conf`:

```ini
# Compact right-side floating panel
windowrulev2 = float, class:^(blade-ctl)$
windowrulev2 = size 420 645, class:^(blade-ctl)$
windowrulev2 = move 100%-430 54, class:^(blade-ctl)$

# Start minimized in system tray
exec-once = ~/.local/bin/blade-ctl --minimized
```

---

## Uninstall

```bash
./install/uninstall.sh
```

---

## Compatibility & Credits
- **Tested Hardware:** Razer Blade 15 (2023) — Model `RZ09-0485` (`VID 0x1532`, `PID 0x029E`).
- **Upstream:** Ported from [ov-ctrl/blade-ctl](https://github.com/ov-ctrl/blade-ctl) (Windows) under **GNU GPL v3.0** — see [LICENSE](LICENSE).
