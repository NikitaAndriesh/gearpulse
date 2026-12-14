# Changelog

All notable changes to **GearPulse** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Unified Gamepad Hub**: Support for DualSense / DualSense Edge / DualShock 4 (lightbar RGB, player LEDs, mute LED, adaptive trigger modes, opt-in Bluetooth full-report unlock), Xbox 360 / Series / Elite 2 (rumble & impulse triggers), Switch Pro (player LEDs), embedded `SDL_GameControllerDB`, 24 interactive controller schematics, and a 120 Hz live input & stick-curve tester.
- **Vendor Gamepad Protocols**: WinRT BLE GATT configuration for **KeyLinker** controllers (Manba One, EasySMX X10/X20, Machenike, NYXI clones — RGB, triggers, M1–M4 back paddles) plus vendor HID protocols for GameSir, 8BitDo, Flydigi, and ZKM.
- **Optional Virtual Controller Remap**: Opt-in ViGEmBus (virtual Xbox 360 / DualShock 4) + HidHide cloaking with automatic `hidhide_journal.json` rollback on disable, crash recovery, or exit (zero bundled drivers).
- **Pro Keyboard + Mouse Macros, Hotkeys & Rhai Scripting**: `Press`, `DoubleTap`, and `Hold` triggers with `Ctrl`/`Alt`/`Shift`/`Win` chords; mouse button & wheel triggers (`Left` with modifier safety guard, `Right`, `Middle`, `X1`, `X2`, `Wheel Up/Down/Left/Right`); interactive keyboard+mouse macro recorder with `Once`, `Repeat`, `While held`, and `Toggle` play modes; `Ctrl+Alt+Pause` kill switch; and sandboxed **Rhai** scripting (`tap`, `combo`, `type_text`, `click`, `double_click`, `mouse_down`, `mouse_up`, `scroll`, `hscroll`, `mouse_move`, `sleep`).
- **Key Tester & Capture-All Learning**: Raw Input multi-interface keyboard grouping, chatter & NKRO diagnostics, automatic ANSI/ISO layout detection (VIA/Vial/Keychron/HID hints + "Learn my keyboard"), and explicit **Start learning** capture-all mode with 2-second `Esc` hold and timeout safety guards.
- **Expanded Keyboard Protocols**: Wired ATK (`108` PIDs), Keychron Hall-Effect actuation/rapid-trigger, Rongyuan (`RY5088`), Vial live support, ZMK Studio launcher, Sinowealth, Sonix, and EVision keyboards.
- **Redesigned Headset Panel**: 8 device-agnostic sound presets (`Flat`, `Bass boost`, `FPS footsteps`, `Music`, `Movie`, `Voice/Podcast`, `Treble boost`, `Night (soft)`), SVG EQ curve preview, custom saved presets, Quick Setup block, collapsible sections, and live hardware read-back verification badges.
- **Redesigned Voice Lab**: 4-slider Quick Setup, collapsible Tone / Cleanup / Dynamics / Effect sections, tunable nasal cut (`400–1200 Hz`, up to `-12 dB`), calibrated RMS downward expander/gate (`-16.9 dB` pause noise reduction), one-clip **Auto-tune**, and K-weighted loudness-matched A/B preview.
- **Interactive Taskbar Battery Widget**: Native docked Windows taskbar strip with auto-hide tracking, optional background/compact modes, hover `#flyout` (live battery/ETA, headset EQ/sidetone, mouse DPI, master volume), and right-click `#panel` (Devices + sparklines, Audio mixer, Settings).
- **Branded Windows Installers & Auto-Updater**: Dark/emerald NSIS (EN/RU selector) and WiX MSI installers, `tauri-plugin-updater` v2 with signed `latest.json` release checks, plus privacy-first crash prompt & redacted GitHub Issue feedback.
- **UI Polish**: Mouse-reactive `AsciiBackdrop`, custom dark/emerald app icon, 13 themes, EN/RU localization, local bundled device photos (`public/devices/`), and an expanded **755-entry** device catalog (incl. 47 controllers).

### Fixed
- Eliminated intermittent Easy-Switch host jumps by adding a process-wide HID++ receiver lock (`hidpp_io.rs`), separating mouse vs. battery `SW_ID`, requiring explicit confirmation for `0x1814` host switches, and removing global `Ctrl+Alt+1/2/3` hotkeys.
- Fixed Raw Input `WM_INPUT` 40-byte keyboard packet filtering in Key Tester and remap source tracking.

## [0.1.0] - Initial Core Architecture

### Added
- **Unified Tauri v2 + Rust Desktop Hub**: Single native Windows executable with zero external sidecars and zero telemetry.
- **Logitech HID++ 2.0 MX Mice**: Native configurator for MX Master 3S/4, MX Anywhere, Lift, M720, and ERGO over Unifying, Bolt, LIGHTSPEED, USB, and Bluetooth, including side thumb wheel → Windows system volume with native volume OSD flyout, SmartShift (`0x2110`/`0x2111`), Hi-Res Scroll (`0x2121`), and Adjustable DPI (`0x2201`).
- **OpenMouse Gaming Mice & Keyboards**: Native `hid_bridge` for DPI stages, polling rate, onboard profiles, lighting, and QMK/VIA layers.
- **Wireless Headsets (HeadsetControl port)**: Native Rust drivers across 12+ headset brands with auto-restore on reconnect.
- **WASAPI Audio Mixer & Voice DSP**: Per-app Windows playback/capture mixing, RNNoise suppression, and global audio hotkeys.
- **Multi-Brand Battery Monitoring**: Vendor HID + Windows Bluetooth SetupAPI discovery, discharge/charge ETAs, local history graphs, and low-battery notifications.
- **Automated Test Suite**: 1,370+ automated unit and protocol tests across Rust (`342` lib tests) and TypeScript (`1,031` tests).

### Performance
- Reduced real-hardware Logitech MX Master 3S detection time from **~37 s** to **~2.75 s** via direct native HID++ 2.0 feature resolution.
