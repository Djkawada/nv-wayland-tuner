# NV Wayland Tuner Pro 🚀

A modern, high-fidelity NVIDIA GPU tuning utility built in Rust, designed specifically for **Wayland** and **Hyprland** users.

## The Problem
Traditionally, NVIDIA overclocking on Linux (clocks/offsets) is tied to the X11 protocol and `Coolbits`. On Wayland sessions, these controls are normally blocked or inaccessible because there is no X server to hold the configuration.

## The Solution: Ghost X11 Proxy 👻
This application uses a clever "Ghost X11" technique. It spawns a headless, invisible X server in the background with `Coolbits` enabled. It then bridges your Wayland-native GUI commands to this background server, allowing you to bypass Wayland's limitations and overclock your RTX card directly.

## Features
- **Native Wayland GUI**: Built with `egui` and `eframe`. Hardware accelerated and ultra-responsive.
- **Live Telemetry**: Real-time graphs for GPU Temperature and Core Clocks.
- **Power Management**: Adjust Power Limits (e.g., 220W to 240W) via NVML.
- **Clock Offsets**: Adjust Core and Memory offsets using the Ghost X11 bridge.
- **Admin Elevation**: Built-in `zenity` elevation to unlock restricted hardware registers.
- **Persistence**: Save profiles to `/etc/nv-wayland-tuner.json` and apply them automatically on boot via an integrated Systemd service.

## Project Status: 🛠 Pre-Release (v0.1.0)
This project is currently a functional prototype developed for an AMD 5800X + RTX 3070 setup on Omarchy/Arch Linux.

- [x] Native Wayland UI
- [x] NVML Integration (Power/Temp/Clocks)
- [x] Live History Graphs
- [x] Ghost X11 Overclocking Bridge
- [x] One-click Admin Elevation
- [x] Auto-apply on Boot (Systemd)
- [ ] Multi-GPU Support (Currently supports Device 0)
- [ ] Custom Fan Curve Editor

## Requirements
- **NVIDIA GPU** (RTX 30-series or newer recommended)
- **NVIDIA Proprietary Drivers** (Open kernel modules supported)
- **Dependencies**: `nvidia-settings`, `xorg-server-xvfb`, `zenity`

## Usage
1. Clone the repo:
   ```bash
   git clone https://github.com/Djkawada/nv-wayland-tuner
   cd nv-wayland-tuner
   ```
2. Run with Cargo:
   ```bash
   cargo run
   ```
3. Inside the app, click **🔐 ADMIN MODE**, then **🚀 INITIALIZE CLOCK PROXY** to unlock all features.

---
*Disclaimer: Overclocking can increase heat and power consumption. Use at your own risk.*
