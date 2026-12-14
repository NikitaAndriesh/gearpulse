# Third-Party Licenses & Attribution

GearPulse is licensed under **GNU Affero General Public License v3.0 or later (AGPL-3.0-or-later)** (see [LICENSE](./LICENSE)).

This project combines and natively ports protocols and components from the following open-source projects, all compatible under GPL-3.0 / AGPL-3.0 (Section 13):

## 1. OpenMouse (`OpenMouse-Project/openmouse`)
- **Repository:** https://github.com/OpenMouse-Project/openmouse
- **Packages:** `@openmouse/protocol`, `@openmouse/keyboard-protocol`
- **License:** GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)
- **Usage:** Frontend mouse/keyboard configuration panels, design tokens, and protocol libraries integrated natively into our Tauri desktop application.

## 2. Wireless-Device-Battery-Monitor / BatteryHub (`krisgfx9/Wireless-Device-Battery-Monitor`)
- **Repository:** https://github.com/krisgfx9/Wireless-Device-Battery-Monitor
- **License:** GNU General Public License v3.0 (`GPL-3.0`)
- **Usage:** Multi-brand wireless battery HID protocols, Windows Bluetooth SetupAPI battery detection, battery runtime/charge intelligence, and device aliases natively ported into Rust (`src-tauri/src/drivers/battery/` and `src-tauri/src/battery_intel.rs`).

## 3. HeadsetControl (`Sapd/HeadsetControl`)
- **Repository:** https://github.com/Sapd/HeadsetControl
- **License:** GNU General Public License v3.0 (`GPL-3.0`)
- **Usage:** Wireless gaming headset HID protocols (Logitech, SteelSeries, Corsair, HyperX, Razer, Sony, Audeze, Sennheiser/EPOS, ROCCAT, Jabra, MCHOSE, Poly/Plantronics) natively ported into Rust (`src-tauri/src/drivers/headset/`).
