# GearPulse Features Guide

A complete per-device and subsystem guide to what GearPulse supports natively on Windows 10/11.

---

## 1. Logitech HID++ 2.0 Mice (`MX` & Bolt / Unifying / Bluetooth)

GearPulse talks directly to Logitech HID++ 2.0 mice over **Logi Bolt**, **Unifying**, **LIGHTSPEED**, **USB**, and **Bluetooth** (`src-tauri/src/drivers/mouse_hidpp.rs`):

- **Fast Receiver Detection**: Direct HID++ 2.0 feature-index resolution with process-wide I/O locking (`hidpp_io.rs`) and separated software IDs (`SW_ID`) so battery polling and mouse configuration never collide.
- **Interactive Multi-Angle Button Map**: Top, Side, and Bottom callout views with one-click assignment of supported HID++ control IDs (`CID`).
- **Thumb Wheel → Windows System Volume**: Uses HID++ `0x2150` thumb wheel reporting to control Windows master volume directly and trigger the native Windows volume OSD flyout (with optional horizontal/reverse direction toggles in Settings).
- **SmartShift & Hi-Res Scroll**: Configure ratchet/free-spin mode (`0x2110` / `0x2111`), auto-disengage force threshold, Hi-Res Scroll (`0x2121`), and scroll inversion.
- **Adjustable DPI (`0x2201`)**: Fine-grained DPI stepping within each mouse's reported min/max/step range.
- **Confirmed Easy-Switch (`0x1814`)**: Switch between paired hosts only through explicit confirmation in the UI (never silently triggered by global hotkeys or stray patches).
- **Per-Mouse Macros & Built-in Hardware Test**: Dedicated **Macros & hotkeys** and **Hardware Test** tabs right inside the mouse workspace.

---

## 2. Gaming Mice & Keyboards (OpenMouse Bridge)

Through its native `hid_bridge` (`src-tauri/src/hid_bridge.rs`), GearPulse embeds the OpenMouse configurator for gaming mice and keyboards without browser WebHID permission prompts:

- **Gaming Mice**: DPI stages, polling rate, lift-off distance, debounce, onboard profiles, per-device lighting, macros, and game profiles across Logitech G, Razer, Pulsar, WLMouse, Endgame Gear, ATK, Attack Shark, MCHOSE, Glorious, Teevolution, Finalmouse, and more.
- **Keyboards (QMK / VIA / Vial / Magnetic HE)**:
  - Layer keymaps, lighting, and onboard macros for VIA/Vial boards, Wooting, Keychron (including Hall-Effect rapid-trigger / actuation curves), ATK, Rongyuan (`RY5088`), Sinowealth, Sonix, EVision, Arbiter, AULA, Glorious, Holtek, Redragon, and ASUS ROG.
  - **ZMK Studio** wireless transport support in the Connect flow.
- **Add / Connect Flow**: Dedicated device pairing & unrecognized-device classification dialog (mark an unknown HID device as mouse or keyboard).

---

## 3. Keyboard Tester, Macros, Hotkeys & Rhai Scripts

Available from every keyboard card (**Tester / Remap / Scripts**) and mouse card (**Macros & hotkeys**):

### Key Tester & Automatic Layout Detection
- **Physical Unit Grouping**: Groups multi-interface Windows Raw Input collections by `VID:PID` and container ID.
- **Automatic Layout Detection**: Resolves keyboard geometry from active VIA/Vial definitions, Keychron definitions, known models, or HID descriptor hints, with manual presets (**Full**, **TKL**, **75%**, **65%**, **60%** in **ANSI** & **ISO**).
- **Learn My Keyboard & Capture-All Learning**: Explicit **Start learning** mode uses a `WH_KEYBOARD_LL` hook to swallow system shortcuts (`Win`, `Alt+Tab`, `Alt+F4`, media keys) so every physical key can be tested safely. Protected by a **2-second `Esc` hold**, `Ctrl+Alt+Pause` kill switch, 60 s idle timeout, 5 min total cap, and automatic exit on focus loss/minimize.
- **Chatter & NKRO Diagnostics**: Tracks live held keys, peak NKRO, and rapid double-actuations (configurable chatter threshold in ms).

### Keyboard + Mouse Macros & Hotkeys (`input_remap`)
- **Trigger Modes & Modifier Chords**: `Press`, `DoubleTap` (`100–2000 ms`), and `Hold` (`100–2000 ms`) with optional `Ctrl` / `Alt` / `Shift` / `Win` chords.
- **Mouse Button & Wheel Triggers**: Bind `Left`, `Right`, `Middle`, `X1`, `X2`, `Wheel Up`, `Wheel Down`, `Wheel Left`, and `Wheel Right`. Bare unmodified `Left` click triggers are blocked at config validation and engine level to prevent locking out your pointer.
- **Macro Editor & Recorder**: Record keyboard keys, mouse clicks/double-clicks, scroll wheel notches, mouse moves, and delays. Play modes include `Once`, `Repeat`, `While held`, and `Toggle`.
- **Per-Device & Per-App Profiles**: Scope rules to specific keyboards/mice (`VID:PID`) and active foreground executables (`appExe`).
- **Global Kill Switch & Self-Trigger Guard**: `Ctrl+Alt+Pause` halts active macros/remaps immediately; synthetic `SendInput` events carry `GEARPULSE_INJECTED_TAG` so macros never retrigger themselves.

### Sandboxed Rhai Scripting
Run custom scripts off the hook thread inside a bounded **Rhai** sandbox (operation & 2-second execution limits) with dry-run testing:
- Keyboard & app helpers: `tap(key)`, `combo(chord)`, `type_text(str)`, `active_app()`, `active_device()`, `log(msg)`
- Mouse & timing helpers: `click(btn)`, `double_click(btn)`, `mouse_down(btn)`, `mouse_up(btn)`, `scroll(notches)`, `hscroll(notches)`, `mouse_move(dx, dy)`, `sleep(ms)` / `sleep_ms(ms)`

---

## 4. Wireless Headsets (`HeadsetControl` Native Port)

GearPulse natively implements wireless headset HID protocols across 12+ brands (Logitech G & ASTRO, SteelSeries Arctis & Nova, Corsair, HyperX, Razer, Sony, Audeze, Sennheiser/EPOS, ROCCAT, Jabra, MCHOSE, Poly, Lenovo):

- **8 Device-Agnostic Sound Presets**: `Flat`, `Bass boost`, `FPS footsteps`, `Music`, `Movie`, `Voice/Podcast`, `Treble boost`, and `Night (soft)`, automatically interpolated in $\log_2$-frequency space to match each headset's real hardware bands and quantized to its step size.
- **Hardware EQ & Curve Preview**: Interactive SVG curve preview, per-band sliders, device stock/slot presets, parametric EQ (where supported), and custom saved presets.
- **Read-Back Verification**: Writes report live status badges (`Verified`, `Mismatch`, `No read-back`, `Pending`) by reading back hardware state when supported.
- **Quick Setup & Collapsible Sections**: Top 4 most-used controls plus organized **Equalizer**, **Microphone** (sidetone, mic volume, noise filter, rotate-to-mute, mute LED), **Power** (inactivity sleep timer, BT on power-on), **Lighting**, and **Advanced** (auto-restore on connect, volume limiter, voice prompts, ANC modes, ChatMix).

---

## 5. GearPulse Voice Lab & Windows WASAPI Mixer

- **WASAPI Per-App Audio Mixer**: Control Windows master output, stereo channel balance, individual recording microphones, and per-application playback sessions (`Discord`, games, browsers, music players) in real time.
- **Voice Lab DSP Chain**:
  - **Quick Setup (4 key sliders)** + collapsible **Tone**, **Cleanup**, **Dynamics**, and **Effect** sections.
  - **Nasal Cut Filter**: Tunable peaking cut (`400–1200 Hz`, up to `-12 dB`) to clean boxy headset-mic midrange peaks.
  - **Neural Noise Reduction**: Local `@jitsi/rnnoise-wasm` noise suppression running inside an AudioWorklet.
  - **Calibrated Expander / Noise Gate**: `4 ms` RMS detector with `2 dB` hysteresis and `80 ms` hold to attenuate interior pause noise without clipping word endings.
  - **Cleanup & Dynamics**: Plosive de-popper, sibilance de-esser, compressor (`1:1`–`12:1`), ceiling limiter, and optional `Radio` / `Robot` voice effects.
- **One-Clip Auto-Tune & Loudness-Matched A/B**: Record a short microphone sample once, click **Auto-tune** to analyze speech vs. room noise floor and configure gain/EQ/NR/gate/compressor, compare **Original vs. Processed** at matched K-weighted loudness, and export dry/wet WAV files locally. Live routing to other apps works with any virtual audio cable (e.g., VB-Cable).

---

## 6. Gamepads & Controllers

- **Broad Discovery**: Combines Windows XInput, native HID (`DualShock 4`, `DualSense`, `DualSense Edge`, `Switch Pro`), USB descriptor heuristics for wireless 2.4 GHz `045E:028E` controllers, and an embedded `SDL_GameControllerDB`.
- **Interactive Schematics & 120 Hz Live Tester**: Visual stick/trigger/button/gyro/touchpad monitoring, stick response curve & deadzone preview, and dual-motor + impulse trigger rumble tests.
- **PlayStation DualSense / DualSense Edge / DS4**: Lightbar RGB, player LEDs, mute LED, adaptive trigger effects (`Feedback`, `Weapon`, `Vibration`, `Bow`, `Gallop`), and opt-in Bluetooth full-report unlock.
- **Xbox & Switch Pro**: Impulse trigger testing (Xbox) and player LEDs (Switch Pro).
- **Vendor Protocols**:
  - **KeyLinker BLE GATT** (Manba One, EasySMX X10/X20, Machenike, NYXI clones): Read/write onboard RGB, trigger travel, and M1–M4 back-paddle mappings over Bluetooth LE without pairing.
  - **HID Vendor Protocols**: Read/config scaffolding for GameSir, 8BitDo, Flydigi, and ZKM (`BIGBIG WON` / Black Shark).
- **Optional System-Level Remap (ViGEmBus + HidHide)**: Off by default and bundles zero drivers. If you choose to install official **ViGEmBus** and **HidHide**, GearPulse can map any controller to a virtual Xbox 360 or DualShock 4 pad with a crash-safe `hidhide_journal.json` rollback guarantee.

---

## 7. Battery Intelligence, Taskbar Widget & App Experience

- **Multi-Brand Battery Discovery**: Merges vendor HID reports, Windows Bluetooth SetupAPI battery levels, discharge/charge rate ETAs, and local battery history sparklines.
- **Native Windows Taskbar Strip**:
  - Docks cleanly inside the Windows taskbar, tracks taskbar auto-hide, and supports optional background & compact modes.
  - **Hover Flyout (`#flyout`)**: Live device batteries + ETAs, quick headset EQ presets & sidetone, HID++ mouse DPI chips, and master volume.
  - **Right-Click Panel (`#panel`)**: Tabbed **Devices** (with battery sparklines), **Audio** (master + per-mic sliders), and **Settings** quick toggles.
- **13 Built-In Themes & Interactive ASCII Backdrop**: Includes `Emerald`, `Light`, `OLED`, `Catppuccin` (`Mocha` / `Macchiato` / `Frappé`), `NieR: Automata`, `Violet`, `Ice`, `Ember`, `Mono`, `Miku`, and `Matt`, with an optional mouse-reactive `AsciiBackdrop` and full English + Russian localization.
- **Signed Auto-Updater & Privacy-First Feedback**: `tauri-plugin-updater` v2 checks GitHub Releases (`latest.json`), while crash prompts and **Send feedback** open pre-filled, automatically redacted GitHub Issue URLs after showing you the full preview (see [PRIVACY.md](PRIVACY.md)).
