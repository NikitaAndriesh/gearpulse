# GearPulse Architecture

GearPulse is a single-binary **Tauri v2 + Rust** Windows desktop application with a **Preact + strict TypeScript** frontend. Unlike multi-suite vendor ecosystems or CLI-wrapper frontends, all HID, Bluetooth, WinRT GATT, XInput, WASAPI audio, and input-remapping engines are compiled natively into `gearpulse_lib` (`src-tauri/src/`).

## High-Level System Overview

```mermaid
flowchart TB
    subgraph Frontend["Preact + TypeScript UI (WebView2)"]
        Shell["HubShell &amp; Embedded OpenMouse<br/>src/hub/ · src/features/"]
        Voice["Voice Lab DSP<br/>Web Audio + RNNoise WASM"]
        Popup["Taskbar Popups<br/>#widget · #flyout · #panel"]
    end

    subgraph IPC["Tauri v2 Typed IPC &amp; Events"]
        Cmd["invoke() Commands &amp; Channels"]
        Bridge["hid_bridge Command Transport<br/>src/bridge/tauri-hid.ts"]
    end

    subgraph Rust["GearPulse Rust Core (src-tauri/src/)"]
        State["AppState &amp; Background Poller<br/>lib.rs · settings.rs"]
        HIDPP["HID++ Lock &amp; Mouse Driver<br/>drivers/hidpp_io.rs · mouse_hidpp.rs"]
        HS["Headset &amp; Battery Drivers<br/>drivers/headset/ · drivers/battery/"]
        GP["Gamepad Stack &amp; Vendors<br/>drivers/gamepad/ · gamepad_vendors/"]
        GPR["Optional ViGEm / HidHide Remap<br/>drivers/gamepad_remap/"]
        IR["Keyboard &amp; Mouse Remap + Rhai<br/>input_remap/"]
        Audio["WASAPI &amp; COM Audio<br/>audio_wasapi.rs · wheel_volume.rs"]
        Strip["Taskbar Strip &amp; Tray<br/>taskbar_widget.rs · taskbar_flyout.rs · tray.rs"]
    end

    subgraph OS["Windows Hardware &amp; OS Interfaces"]
        HID["hidapi (USB / 2.4 GHz HID)"]
        BT["SetupAPI Bluetooth &amp; WinRT BLE GATT"]
        Win32["Win32 LL Hooks, Raw Input &amp; SendInput"]
        WASAPI["Windows Core Audio / WASAPI"]
    end

    Shell --> Cmd
    Shell --> Bridge
    Popup --> Cmd
    Voice --> Audio

    Cmd --> State
    Bridge --> HID
    State --> HIDPP
    State --> HS
    State --> GP
    State --> GPR
    State --> IR
    State --> Audio
    State --> Strip

    HIDPP --> HID
    HS --> HID
    HS --> BT
    GP --> HID
    GP --> BT
    GPR --> Win32
    IR --> Win32
    Audio --> WASAPI
```

## Key Architectural Invariants

### 1. Zero Sidecars, Native Protocol Ports
Instead of spawning external CLI tools (`headsetcontrol.exe`, `BatteryHub.exe`, etc.), GearPulse natively implements:
- **HeadsetControl protocols** (`src-tauri/src/drivers/headset/`): Logitech HID++ / Centurion, SteelSeries Arctis & Nova, Corsair/HyperX, Razer/Sony, Audeze, EPOS/Jabra/Poly, and Lenovo.
- **Wireless-Device-Battery-Monitor protocols** (`src-tauri/src/drivers/battery/`): Vendor HID battery queries, Windows Bluetooth SetupAPI battery discovery (`bluetooth_win.rs`), and discharge/charge rate estimation (`battery_intel.rs`).
- **OpenMouse WebHID Bridge** (`src-tauri/src/hid_bridge.rs` + `src/bridge/tauri-hid.ts`): Exposes native `hidapi` enumeration and input/output/feature reports to `@openmouse/protocol` and `@openmouse/keyboard-protocol` over Tauri IPC.

### 2. Process-Wide HID++ Receiver Arbitration
Logitech Bolt and Unifying receivers multiplex multiple paired devices on a single HID interface. Uncoordinated requests from battery polling and mouse configuration threads can cause root `getFeature` replies (which do not echo the queried feature ID) to collide.
- `src-tauri/src/drivers/hidpp_io.rs` serializes HID++ I/O across threads with a process-wide mutex.
- Battery polling and `mouse_hidpp` use distinct software IDs (`SW_ID`) so responses never cross-talk.
- Easy-Switch channel changes (`0x1814`) require an explicit confirmed frontend request (`applyConfirmedHidppHostSwitch`) and are rejected in generic settings patches.

### 3. Input Remap, Macros & Sandboxed Rhai
`src-tauri/src/input_remap/` runs an off-UI Win32 hook & Raw Input worker (`RemapRuntimeWorker`):
- **Hooks & Raw Input**: Combines `WH_KEYBOARD_LL`, `WH_MOUSE_LL`, and `WM_INPUT` (`RIM_TYPEKEYBOARD` / `RIM_TYPEMOUSE`) for per-device (`VID:PID`) and per-app (`appExe`) rule scoping.
- **Self-trigger suppression**: Every synthetic `SendInput` keyboard/mouse event carries `GEARPULSE_INJECTED_TAG` in `dwExtraInfo`, ignored by hooks and Key Tester capture.
- **Safety guards**: Bare left-click triggers without modifiers are rejected; active macros/loops honor cancellation tokens (`Once`, `Repeat`, `WhileHeld`, `Toggle`) and a global kill shortcut (`Ctrl+Alt+Pause`); Key Tester Capture-All learning auto-exits on 2 s `Esc` hold, 60 s idle, 5 min max, minimize-to-tray, or exit.
- **Rhai sandbox** (`script_runner.rs`): Executes scripts on a dedicated worker thread with operation/time bounds (`max_operations` / `2 s` limit) and a curated keyboard/mouse/app API (`tap`, `combo`, `type_text`, `click`, `double_click`, `mouse_down`, `mouse_up`, `scroll`, `hscroll`, `mouse_move`, `sleep`, `active_app`, `active_device`).

### 4. Voice Lab Audio Chain
`VoiceStudio` (`src/hub/VoiceStudio.tsx`) and `voiceProcessor.ts` share a unified DSP architecture across **Live routing**, **A/B loop preview**, and **Offline WAV export**:
1. Input gain
2. High-pass low-cut filter (`5–160 Hz`)
3. 3-band tone EQ (`150 Hz` Bass, `1.8 kHz` Presence, `7 kHz` Air) + adjustable peaking nasal cut (`400–1200 Hz`, up to `-12 dB`, `Q = 2.4`)
4. `@jitsi/rnnoise-wasm` neural noise suppression (48 kHz frames)
5. Plosive de-popper & sibilance de-esser
6. RMS-smoothed downward expander / noise gate (`4 ms` RMS smoothing, `2 dB` hysteresis, `80 ms` hold, `5:1` capped at `20 dB`)
7. Compressor (`1:1`–`12:1`), ceiling limiter, and optional `Radio` / `Robot` voice effects

A/B preview uses K-weighted loudness matching (`src/voice-lab/loudness.ts`) so wet/dry comparisons stay perceptually level-matched while keeping WAV export and live routing at configured gain.

### 5. Gamepads & Optional Virtual Controllers
`src-tauri/src/drivers/gamepad/` merges Windows XInput, `hidapi` (DualShock 4, DualSense, DualSense Edge, Switch Pro), USB descriptor heuristics (for 3rd-party `045E:028E` wireless dongles), and an embedded `SDL_GameControllerDB`.
- `drivers/gamepad_vendors/` adds vendor-specific HID and WinRT Bluetooth LE GATT configuration (`KeyLinker` for Manba One / EasySMX / clones, `GameSir`, `8BitDo`, `Flydigi`, `ZKM`).
- `drivers/gamepad_remap/` provides optional system-level virtual Xbox 360 / DualShock 4 remapping via user-installed **ViGEmBus** and **HidHide**. Before modifying HidHide cloaking, GearPulse writes `hidhide_journal.json` so any GearPulse-owned delta is cleanly reverted on disable, crash recovery startup, or exit.

### 6. Taskbar Battery Strip & Multi-Window Shell
GearPulse spawns lightweight secondary frameless windows over the same Vite bundle:
- `#widget` (`WidgetOverlay.tsx`): Floating always-on-top battery pill.
- Native Win32 Taskbar Strip (`taskbar_widget.rs` + `taskbar_dock.rs` + `taskbar_render.rs`): Docks inside the Windows taskbar, respects taskbar auto-hide, and offers hover (`#flyout`) and right-click (`#panel`) interactive WebView2 popups managed by `taskbar_flyout.rs` (`HoverStateMachine`, DPI-aware monitor clamping).

## Build & Distribution Pipeline

- **Development**: `npm run tauri dev` serves Preact via Vite (`localhost:1420`) inside Tauri WebView2.
- **Release & Auto-Updater**: [`.github/workflows/release.yml`](../.github/workflows/release.yml) builds signed NSIS (`.exe`) and WiX (`.msi`) installers using `tauri-release.conf.json`, publishing `latest.json` for `tauri-plugin-updater` v2 (see [RELEASING.md](RELEASING.md)).
- **Device Catalog Overlay**: [`src-tauri/data/devices-db.json`](../src-tauri/data/devices-db.json) bundles 755 VID/PID entries and can be hot-overridden at runtime from **Settings → Advanced → Device Database** or synced weekly via [`.github/workflows/sync-upstream.yml`](../.github/workflows/sync-upstream.yml).
