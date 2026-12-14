<a id="top"></a>

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/logo-wordmark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/logo-wordmark-light.svg" />
  <img src="docs/assets/brand/logo-wordmark.svg" alt="GearPulse" width="360" />
</picture>

<h1>GearPulse</h1>

**One native Windows desktop hub for gaming mice, keyboards, wireless headsets, gamepads, and microphone DSP — built in Rust.**

No vendor bloat. No sidecar executables. No telemetry.

[![CI](https://img.shields.io/github/actions/workflow/status/NikitaAndriesh/gearpulse/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=white&label=CI&color=22c55e)](https://github.com/NikitaAndriesh/gearpulse/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/NikitaAndriesh/gearpulse?include_prereleases&style=flat-square&logo=github&logoColor=white&label=release&color=10b981)](https://github.com/NikitaAndriesh/gearpulse/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20(x64)-0078D6?style=flat-square&logo=windows&logoColor=white)](https://github.com/NikitaAndriesh/gearpulse)
[![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Rust](https://img.shields.io/badge/backend-100%25%20Rust-16a34a?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![TypeScript](https://img.shields.io/badge/TypeScript-strict-3178C6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![License](https://img.shields.io/badge/license-AGPL--3.0--or--later-22c55e?style=flat-square)](LICENSE)

<p>
  <a href="#-installation--quick-start">Download</a> ·
  <a href="#-features">Features</a> ·
  <a href="docs/FEATURES.md">Docs</a> ·
  <a href="https://github.com/NikitaAndriesh/gearpulse/wiki">Wiki</a> ·
  <a href="#-roadmap">Roadmap</a> ·
  <a href="https://github.com/NikitaAndriesh/gearpulse/discussions">Discussions</a> ·
  <a href="https://github.com/NikitaAndriesh/gearpulse/issues/new/choose">Report a bug</a>
</p>

<br />

<img src="docs/assets/readme/hero-demo.gif" alt="GearPulse Walkthrough — Devices Home, MX Master 3S, Headset EQ, and DualSense" width="880" />

</div>

---

## 📋 Table of Contents

- [Why GearPulse?](#-why-gearpulse)
- [Features](#-features)
- [Screenshots](#-screenshots)
- [Supported Devices](#-supported-devices)
- [How GearPulse Compares](#-how-gearpulse-compares)
- [Architecture](#-architecture)
- [Tech Stack](#-tech-stack)
- [Privacy & Local-First Design](#-privacy--local-first-design)
- [Installation & Quick Start](#-installation--quick-start)
- [Build from Source & Testing](#-build-from-source--testing)
- [Project Structure](#-project-structure)
- [Roadmap](#-roadmap)
- [FAQ](#-faq)
- [Contributing, Support & Security](#-contributing-support--security)
- [Community & Contributors](#-community--contributors)
- [License & Credits](#-license--credits)

---

## ⚡ Why GearPulse?

Gaming peripherals usually force you to run one heavyweight background suite per brand — Logitech G HUB, Options+, Razer Synapse, Corsair iCUE, SteelSeries GG — each with its own background services, accounts, and telemetry.

**GearPulse** compiles proven open-source device protocols into **one native Tauri v2 + Rust Windows app** that talks directly to your hardware over HID, Windows Bluetooth, WinRT BLE GATT, XInput, and WASAPI:

- **Zero sidecars:** Mouse, headset, battery, gamepad, and macro engines run inside one native Rust binary.
- **Fast detection:** Direct HID++ 2.0 feature resolution cut real-hardware MX Master 3S detection from **~37 s** to **~2.75 s**.
- **Privacy-first:** No accounts, no cloud sync, no analytics, no automatic crash uploads.

> [!NOTE]
> GearPulse bundles **zero kernel drivers** and **zero external sidecars**. Optional system-level gamepad virtualizers ([ViGEmBus](https://github.com/nefarius/ViGEmBus) / [HidHide](https://github.com/nefarius/HidHide)) and virtual audio cables (such as VB-Cable for live Voice Lab routing into Discord/OBS) remain strictly opt-in and user-installed.

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## ✨ Features

<table>
  <tr>
    <td width="33%" valign="top">
      <strong>🖱️ Logitech MX &amp; HID++ Mice</strong><br />
      Remap buttons, map thumb wheel → Windows volume OSD, tune SmartShift, Hi-Res Scroll, DPI, and confirmed Easy-Switch over Bolt/Unifying/BT.
    </td>
    <td width="33%" valign="top">
      <strong>⚡ Gaming Mice &amp; Keyboards</strong><br />
      Native OpenMouse bridge for DPI stages, polling rate, onboard profiles, RGB lighting, QMK/VIA/Vial layers, Keychron/Wooting HE rapid trigger, and ZMK Studio.
    </td>
    <td width="33%" valign="top">
      <strong>⌨️ Key Tester, Macros &amp; Rhai</strong><br />
      Raw Input chatter/NKRO tester with auto-detected ANSI/ISO layouts, Capture-All learning, Press/DoubleTap/Hold keyboard+mouse macros, and sandboxed Rhai scripts.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <strong>🎧 Wireless Headsets</strong><br />
      8 sound presets mapped to real hardware bands, SVG EQ curve, custom presets, sidetone, sleep timer, rotate-to-mute, and live read-back verification.
    </td>
    <td width="33%" valign="top">
      <strong>🎙️ Voice Lab &amp; WASAPI Mixer</strong><br />
      Real-time RNNoise suppression, tunable nasal cut (400–1200 Hz), calibrated gate, compressor/limiter, one-clip Auto-tune, loudness-matched A/B, and per-app mixer.
    </td>
    <td width="33%" valign="top">
      <strong>🎮 Gamepads &amp; Controllers</strong><br />
      DualSense adaptive triggers &amp; lightbar, Xbox impulse triggers, Switch Pro LEDs, KeyLinker BLE (Manba One paddles/RGB), 120 Hz live tester, and optional ViGEm/HidHide.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <strong>🔋 Battery &amp; Taskbar Widget</strong><br />
      Vendor HID + Windows Bluetooth battery discovery, drain/charge ETAs, sparklines, docked taskbar strip with auto-hide tracking, hover flyout, and right-click panel.
    </td>
    <td width="33%" valign="top">
      <strong>🎨 Themes &amp; Bilingual UI</strong><br />
      13 built-in dark and light themes (Emerald, Light, OLED, Catppuccin, NieR: Automata, etc.), interactive ASCII backdrop, and full English + Russian localization.
    </td>
    <td width="33%" valign="top">
      <strong>🔄 Signed Updates &amp; Diagnostics</strong><br />
      Cryptographically verified GitHub Release updates via <code>tauri-plugin-updater</code> v2 and privacy-masked HID / crash reports with full pre-send review.
    </td>
  </tr>
</table>

> 📖 For full per-device details, read the **[Complete Features Guide](docs/FEATURES.md)**.

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 📸 Screenshots

### Devices Home (Dark & Light Themes)
<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/readme/home-dark.png" alt="GearPulse Devices Home — Dark Theme" />
      <p align="center"><em>Dark theme (Emerald) — mice, headsets, gamepads, and keyboards with interactive ASCII backdrop</em></p>
    </td>
    <td width="50%">
      <img src="docs/assets/readme/home-light.png" alt="GearPulse Devices Home — Light Theme" />
      <p align="center"><em>Light theme — automatic offline device artwork and live battery badges</em></p>
    </td>
  </tr>
</table>

### Device Workspaces, Audio & Tools
<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/readme/mouse-button-map.png" alt="MX Master 3S Interactive Button Map" />
      <p align="center"><em>Logitech MX Master 3S — multi-angle button callout map, thumb wheel volume &amp; Easy-Switch</em></p>
    </td>
    <td width="50%">
      <img src="docs/assets/readme/headset-eq.png" alt="Wireless Headset 8 Sound Presets & Verified EQ" />
      <p align="center"><em>Wireless Headset — 8 sound presets, SVG EQ curve, Quick Setup &amp; read-back Verified pills</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/readme/voice-studio.png" alt="GearPulse Voice Lab with Auto-Tune & Waveform" />
      <p align="center"><em>Voice Lab — one-clip Auto-tune, waveform, loudness-matched A/B, RNNoise &amp; nasal cut</em></p>
    </td>
    <td width="50%">
      <img src="docs/assets/readme/gamepad-panel.png" alt="Gamepad Panel — DualSense Schematic & Live Tester" />
      <p align="center"><em>Gamepad Hub — interactive schematics, 120 Hz live stick/trigger tester, rumble &amp; DualSense FX</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/readme/keyboard-tester.png" alt="Keyboard Tester with Chatter & NKRO" />
      <p align="center"><em>Key Tester — auto-detected ANSI/ISO layout, held/tested/chatter key states &amp; Capture-All learning</em></p>
    </td>
    <td width="50%">
      <img src="docs/assets/readme/macros-hotkeys.png" alt="Keyboard & Mouse Macros & Hotkeys" />
      <p align="center"><em>Macros &amp; Hotkeys — Press/DoubleTap/Hold triggers, chords, mouse+keyboard recorder &amp; Rhai scripts</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/readme/taskbar-widget.png" alt="Taskbar Widget Hover Flyout & Right-Click Panel" />
      <p align="center"><em>Taskbar Battery Widget — hover quick flyout (left) and right-click control panel with sparklines (right)</em></p>
    </td>
    <td width="50%">
      <img src="docs/assets/readme/settings.png" alt="GearPulse Settings & Taskbar Strip Live Preview" />
      <p align="center"><em>Settings — language switcher, autostart, taskbar strip preview, 13 themes &amp; ASCII backdrop</em></p>
    </td>
  </tr>
</table>

<details>
<summary><strong>📦 Windows Installer Preview (NSIS Setup)</strong></summary>
<br />
<p align="center">
  <img src="docs/assets/readme/installer.png" alt="GearPulse Branded NSIS Windows Installer" width="760" /><br />
  <em>Per-user NSIS installer with dark emerald branding and English / Russian language selector</em>
</p>
</details>

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🧩 Supported Devices

The bundled device catalog ([`src-tauri/data/devices-db.json`](src-tauri/data/devices-db.json)) contains **755 VID/PID entries**, supplemented by Raw Input, Windows Bluetooth SetupAPI, WinRT BLE GATT, XInput, and an embedded `SDL_GameControllerDB`:

| Category | Catalog Entries | Highlights & Protocols |
| --- | :---: | --- |
| **⌨️ Keyboards** | **360** | Keychron (incl. HE), Wooting, VIA & Vial, ZMK Studio, ATK, Rongyuan (`RY5088`), Sinowealth, Sonix, EVision, ASUS ROG, Razer, Logitech G, Arbiter, AULA, Glorious, Holtek, Redragon |
| **🖱️ Mice** | **197** | Logitech MX (`0x2150` thumb wheel, SmartShift, Easy-Switch) & G series, Razer, Pulsar, WLMouse, Endgame Gear, Glorious, ATK, Attack Shark, MCHOSE, Teevolution, Finalmouse |
| **🎧 Headsets** | **143** | Logitech G & ASTRO, SteelSeries Arctis & Nova, Corsair, HyperX, Razer, Sony, Audeze, Sennheiser/EPOS, ROCCAT, Jabra, MCHOSE, Poly, Lenovo |
| **🎮 Controllers** | **47** | Sony DualSense / DualSense Edge / DualShock 4, Xbox 360 / Series / Elite 2, Switch Pro, KeyLinker BLE (Manba One, EasySMX, Machenike, NYXI), GameSir, 8BitDo, Flydigi, ZKM |
| **🔌 Other** | **8** | Receivers, dongles, and wireless accessories (plus user classification for unrecognized HID devices) |

> **Hot-updatable catalog:** Override or extend [`devices-db.json`](src-tauri/data/devices-db.json) at runtime from **Settings → Advanced → Device Database** without rebuilding. If your device is missing, generate a privacy-masked HID dump in **Settings → Advanced → Diagnostics** and open a [Device Support Request](.github/ISSUE_TEMPLATE/device_request.yml).

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## ⚖️ How GearPulse Compares

| Capability | **GearPulse** | Logitech G HUB / Options+ | OpenRGB | HeadsetControl | Solaar |
| --- | :---: | :---: | :---: | :---: | :---: |
| **Platform** | Windows 10/11 | Windows / macOS | Win / Linux / macOS | Win / Linux / macOS | Linux |
| **Logitech MX (SmartShift, Thumb Wheel OSD)** | ✅ Native HID++ 2.0 | ✅ Official | ❌ | ❌ | ✅ Linux HID++ |
| **Gaming Mice & QMK/VIA/HE Keyboards** | ✅ Native Bridge | ⚠️ Brand-locked | ⚠️ RGB only | ❌ | ❌ |
| **Keyboard + Mouse Macros & Rhai Scripts** | ✅ Built-in | ⚠️ Brand-locked | ❌ | ❌ | ⚠️ Rules only |
| **Wireless Headset EQ, Sidetone & Sleep** | ✅ 8 Presets + Readback | ⚠️ Brand-locked | ❌ | ✅ CLI / C++ | ❌ |
| **Gamepads (DualSense, Xbox, KeyLinker BLE)** | ✅ Unified + Optional ViGEm | ❌ | ❌ | ❌ | ❌ |
| **Voice Lab DSP & WASAPI App Mixer** | ✅ RNNoise + Auto-tune | ⚠️ Blue VO!CE only | ❌ | ❌ | ❌ |
| **Taskbar Battery Strip + Flyout** | ✅ Docked Win32 + WebView | ❌ | ❌ | ❌ | ⚠️ Tray menu |
| **Zero Accounts & Zero Telemetry** | ✅ 100% Local | ❌ Cloud / Telemetry | ✅ Local | ✅ Local | ✅ Local |

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🏗️ Architecture

```mermaid
flowchart LR
    UI["Preact + Strict TypeScript<br/>(Tauri v2 WebView2)"] -->|"Typed IPC &amp; hid_bridge"| Core["GearPulse Rust Core<br/>(gearpulse_lib)"]
    Core --> HID["hidapi + HID++ 2.0<br/>Mice, Keyboards, Headsets"]
    Core --> BT["SetupAPI BT &amp; WinRT BLE GATT<br/>Batteries &amp; KeyLinker Pads"]
    Core --> GP["XInput + Gamepad Remap<br/>DualSense, Switch, Optional ViGEm"]
    Core --> Remap["Win32 Hooks, Raw Input &amp; Rhai<br/>Key Tester, Macros, Hotkeys"]
    Core --> Audio["Windows WASAPI &amp; COM<br/>App Mixer, Voice Lab, Volume OSD"]
    Core --> Strip["Taskbar Strip, Flyout &amp; Tray<br/>#widget · #flyout · #panel"]
    HID --> DB["devices-db.json<br/>755 Entries + Runtime Overlay"]
```

<details>
<summary><strong>Animated Core Dataflow Overview (SVG)</strong></summary>
<br />
<p align="center">
  <img src="docs/assets/readme/hero-pulse.svg" alt="GearPulse Core Architecture Diagram" width="100%" />
</p>
</details>

For module boundaries, HID++ receiver locking, Voice DSP signal order, and input safety invariants, see **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**.

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🧰 Tech Stack

<details>
<summary><strong>View full frontend &amp; Rust backend dependency breakdown</strong></summary>

### Frontend (`package.json`)
| Package | Role in GearPulse |
| --- | --- |
| `preact` (`^10.29.8`) | Lightweight UI runtime (aliased for React compatibility via Vite) |
| `typescript` (`^5.8.3`) | Strict static typing (`strict`, `noUncheckedIndexedAccess`) |
| `vite` (`^6.3.5`) | Fast dev server (`localhost:1420`) and production bundler |
| `@tauri-apps/api` (`^2.5.0`) | Typed IPC `invoke`, events, channels, and multi-window coordination |
| `@tauri-apps/plugin-updater` / `process` / `notification` / `shell` | Signed GitHub Release auto-updates, relaunch, battery alerts, and external URL opening |
| `@openmouse/protocol` (`0.78.0`) & `@openmouse/keyboard-protocol` (`1.19.0`) | Gaming mouse & keyboard (QMK/VIA/HE) device drivers bridged over `hid_bridge` |
| `@jitsi/rnnoise-wasm` (`^0.2.1`) | Local WebAssembly neural noise suppression inside Voice Lab AudioWorklets |
| `lucide-react` (`^1.43.0`) | Crisp vector iconography across hub, settings, and taskbar popups |
| `xz-decompress` (`^0.2.3`) | Firmware / asset decompression support for device workspaces |

### Rust Backend (`src-tauri/Cargo.toml`)
| Crate | Role in GearPulse |
| --- | --- |
| `tauri` (`2`, `tray-icon`, `image-png`) | Multi-window Windows desktop shell, system tray, and WebView2 IPC |
| `tokio` (`1`) | Async background polling, debounced device refresh, and popup timers |
| `hidapi` (`2.6`) | Cross-device USB / 2.4 GHz HID enumeration and report I/O |
| `windows-sys` (`0.61`) | Win32 `SetupAPI`, Raw Input (`WM_INPUT`), `WH_KEYBOARD_LL`/`WH_MOUSE_LL` hooks, `SendInput`, XInput, taskbar docking & WASAPI bindings |
| `windows` (`0.61`) | WinRT Bluetooth LE GATT client for wireless vendor controllers (KeyLinker) |
| `rhai` (`1.27`) | Sandboxed embedded scripting engine for keyboard/mouse macros & hotkeys |
| `vigem-client` (`0.1`, `unstable_ds4`) | Optional virtual Xbox 360 / DualShock 4 emulation (requires user-installed ViGEmBus) |
| `serde` / `serde_json` (`1`) | Typed IPC serialization, settings persistence, and `devices-db.json` catalog loading |
| `chrono` (`0.4`) & `crc32fast` (`1`) | Battery history timestamps and HID/gamepad report checksums |

</details>

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🔒 Privacy & Local-First Design

> [!TIP]
> **100% local processing:** Voice Lab audio never leaves your PC, there are **zero analytics or background crash uploaders**, and GitHub feedback forms redact local paths, HID instance paths, serials, and tokens before you review them in your browser.

- **Local Storage Only:** Settings, aliases, headset presets, battery history, and remap rules live in your local `app_data_dir`.
- **Opt-In Diagnostics:** Crash recovery prompts (`%TEMP%\gearpulse-crash.log`) and **Send feedback** open a pre-filled `github.com/.../issues/new` browser form only after you inspect and submit it yourself.
- **Full Policy:** Read **[docs/PRIVACY.md](docs/PRIVACY.md)** for exact redaction patterns and storage details.

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🚀 Installation & Quick Start

### Quick Start (3 Steps)

1. **Download** the latest Windows installer (`GearPulse_*_x64-setup.exe` NSIS or `.msi`) from [GitHub Releases](https://github.com/NikitaAndriesh/gearpulse/releases).
2. **Run the installer** (Windows 10 `1809+` or Windows 11 `x64`, Microsoft Edge WebView2 Runtime).
3. **Close competing vendor suites** (G HUB, Options+, Synapse, iCUE, GG) if you see HID access conflicts, then click any connected card in GearPulse.

> [!WARNING]
> **Windows SmartScreen notice:** Early community releases may not yet carry an EV Authenticode signature. If SmartScreen prompts on first launch, click **More info → Run anyway**, or build directly from source below.

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🛠️ Build from Source & Testing

### Prerequisites (Windows 10 / 11 x64)
- [Node.js 20+](https://nodejs.org/) (CI uses **Node.js 24**) and `npm`
- [Rust stable](https://rustup.rs/) (`x86_64-pc-windows-msvc`)
- **Microsoft C++ Build Tools** with the **Windows SDK**
- **Git** & **WebView2 Runtime** (preinstalled on Windows 11)

```powershell
# 1. Clone and install frontend dependencies
git clone https://github.com/NikitaAndriesh/gearpulse.git
cd gearpulse
npm install

# 2. Run in development mode with hot reload
npm run tauri dev

# 3. Build unsigned local release binary & MSI / NSIS installers
npm run tauri build
```

### Automated Test Suite (**1,370+ tests**)

```powershell
# TypeScript type-check & production Vite bundle
npm run build

# Run TypeScript unit & protocol tests (Node 22+)
$tsTests = Get-ChildItem src -Recurse -Include "*.test.ts","*.test.tsx" | ForEach-Object { $_.FullName }
node --experimental-strip-types --test $tsTests

# Run Rust library unit & driver tests
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 📂 Project Structure

<details>
<summary><strong>Browse repository layout</strong></summary>

```text
gearpulse/
├── .github/                  # CI, signed Release & upstream sync workflows, issue/PR templates
├── docs/                     # Features, architecture, privacy, releasing guides & README assets
├── public/devices/           # Bundled offline device photos & controller schematics
├── src/                      # Preact + strict TypeScript frontend
│   ├── app/                  # Embedded OpenMouse workspace shell
│   ├── bridge/               # Tauri IPC <-> WebHID transport bridge
│   ├── device/               # Per-brand keyboard & mouse protocol clients
│   ├── features/             # Devices home, Keyboard Tools (tester/macros/Rhai), settings
│   ├── feedback/             # Redacted crash prompt & GitHub Issue form builder
│   ├── gamepad/              # Gamepad UI, live tester, KeyLinker BLE & ViGEm remap panel
│   ├── hub/                  # HubShell, MX mouse, Headset presets/EQ, Voice Lab, WASAPI mixer
│   ├── update/               # Signed auto-updater UI & scheduling logic
│   ├── voice-lab/            # AudioWorklets, RNNoise, loudness matcher, offline DSP & auto-tune
│   └── widget/               # Taskbar hover flyout (#flyout) & right-click panel (#panel)
└── src-tauri/                # Native Rust backend (gearpulse_lib)
    ├── data/devices-db.json  # 755-entry bundled VID/PID hardware catalog
    ├── installer/            # Branded NSIS & WiX installer BMP assets
    └── src/
        ├── drivers/          # HID++ mice, headsets, battery discovery, gamepads & ViGEm remap
        ├── input_remap/      # Win32 hooks, Raw Input, macros, hotkeys & sandboxed Rhai runner
        ├── audio_wasapi.rs   # Windows Core Audio / WASAPI mixer & thumb-wheel OSD volume
        └── taskbar_*.rs      # Docked Windows taskbar strip, hover state machine & flyout/panel
```

</details>

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🗺️ Roadmap

- [ ] **Expanded mouse & headset protocol families**: CompX `0x08`, Rapoo, Telink `0x248A`, and BLK/MCHOSE `0x55` headset read/write coverage
- [ ] **More Chinese & Hall-Effect keyboard drivers**: Broader Rongyuan / OEM web-driver protocol parity
- [ ] **Full vendor HID gamepad writes**: Live calibration & profile writing for GameSir, 8BitDo, Flydigi, and ZKM
- [ ] **Code-signed Windows releases**: Eliminate SmartScreen warnings on first install
- [ ] **Per-game automatic profile switching** across mice, headsets, and controllers

Have a suggestion? Share it in [GitHub Discussions](https://github.com/NikitaAndriesh/gearpulse/discussions)!

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## ❓ FAQ

<details>
<summary><strong>Does GearPulse require Logitech G HUB, Options+, Synapse, or iCUE to be installed?</strong></summary>
<br />
No. GearPulse communicates directly with your hardware over USB / 2.4 GHz HID, Bluetooth, and XInput. Running vendor suites alongside GearPulse can cause both apps to compete for the same HID interface.
</details>

<details>
<summary><strong>How does the MX Master side thumb wheel volume control work?</strong></summary>
<br />
GearPulse enables HID++ 2.0 thumb wheel reporting (<code>0x2150</code>) and maps rotation directly to Windows system master volume, triggering the native Windows volume OSD flyout without Logi Options+.
</details>

<details>
<summary><strong>How do I stop Capture-All learning or an active macro?</strong></summary>
<br />
Hold <code>Esc</code> for <strong>2 seconds</strong> to exit Key Tester Capture-All learning (it also auto-stops after 60 s idle or 5 min total). Press <code>Ctrl + Alt + Pause</code> at any time to immediately halt all active macros and remapping.
</details>

<details>
<summary><strong>Can I use Voice Lab in Discord, OBS, or games?</strong></summary>
<br />
Yes. Voice Lab includes built-in recording, one-clip Auto-tune, and loudness-matched A/B preview out of the box. To route live processed microphone audio to other Windows apps, install a virtual audio cable (such as VB-Cable) and select its input as your live output sink inside Voice Lab.
</details>

<details>
<summary><strong>Are ViGEmBus or HidHide required for gamepads?</strong></summary>
<br />
No. Detection, live testing, rumble, DualSense adaptive triggers/lightbar, Switch Pro LEDs, and KeyLinker BLE editing work out of the box. ViGEmBus and HidHide are strictly optional if you want system-level virtual controller remapping.
</details>

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🤝 Contributing, Support & Security

- **Support & Questions:** See [SUPPORT.md](SUPPORT.md) or join [GitHub Discussions](https://github.com/NikitaAndriesh/gearpulse/discussions).
- **Contributing:** Read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a PR.
- **Security:** Please report vulnerabilities privately per [SECURITY.md](SECURITY.md).

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 🌟 Community & Contributors

<a href="https://www.star-history.com/#NikitaAndriesh/gearpulse&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=NikitaAndriesh/gearpulse&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=NikitaAndriesh/gearpulse&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=NikitaAndriesh/gearpulse&type=Date" width="680" />
  </picture>
</a>

<br />

<a href="https://github.com/NikitaAndriesh/gearpulse/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=NikitaAndriesh/gearpulse" alt="GearPulse Contributors" />
</a>

<p align="right"><a href="#top">↑ Back to top</a></p>

---

## 📄 License & Credits

GearPulse is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. See [LICENSE](LICENSE) for the full text and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for detailed upstream notices.

| Upstream Project | License | Role in GearPulse |
| --- | --- | --- |
| [**OpenMouse**](https://github.com/OpenMouse-Project/openmouse) | `AGPL-3.0-or-later` | Mouse & keyboard UI workspaces, design tokens, and `@openmouse/*` protocols |
| [**Wireless-Device-Battery-Monitor**](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) | `GPL-3.0` | Multi-brand battery HID drivers, Windows Bluetooth discovery, runtime intelligence |
| [**HeadsetControl**](https://github.com/Sapd/HeadsetControl) | `GPL-3.0` | Wireless headset HID drivers across 12+ brands |

### Disclaimer
GearPulse is an independent community project and is not affiliated with, endorsed by, or sponsored by Logitech, Razer, SteelSeries, Corsair, HyperX, Sony, Keychron, or any other manufacturer. Some settings are written directly to device firmware; use at your own risk.

---

<div align="center">
  <sub>Licensed under <a href="LICENSE">AGPL-3.0-or-later</a> · Made with <strong>Rust</strong> and <strong>Tauri</strong></sub>
</div>
