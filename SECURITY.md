# Security Policy

## Scope & Architecture

GearPulse is a local-only Windows desktop application (`AGPL-3.0-or-later`) that communicates directly with USB/2.4 GHz HID devices, Windows Bluetooth / WinRT BLE GATT, XInput, and Windows WASAPI interfaces.

- **No network runtime or telemetry:** GearPulse exposes no local HTTP/WebSocket server, collects no analytics, and transmits nothing automatically (see [docs/PRIVACY.md](docs/PRIVACY.md)).
- **Privacy-masked diagnostics & feedback:** Built-in HID support dumps and crash/feedback previews redact local user profile paths, OS HID/USB device paths, hardware serial numbers, and token-like strings before opening GitHub in your browser.
- **Sandboxed scripting & input safety:** Rhai scripts run off the Win32 hook thread with execution-step and timeout limits (`2 s`). Input remapping blocks bare unmodified left-click capture, ignores `GEARPULSE_INJECTED_TAG` synthetic inputs, and exposes an immediate `Ctrl+Alt+Pause` kill shortcut.
- **Driver & updater boundaries:** Optional ViGEmBus / HidHide support bundles no kernel drivers and records a rollback journal (`hidhide_journal.json`) before modifying device cloaking. Auto-updates verify cryptographic signatures via `tauri-plugin-updater` v2.

## Supported Versions

| Version | Supported |
| --- | :---: |
| `0.1.x` | ✅ |

## Reporting a Vulnerability

If you discover a security vulnerability (for example, in HID report parsing, IPC command validation, Rhai script sandboxing, HidHide journal handling, or updater verification):

1. **Do not** open a public GitHub issue with exploit details.
2. Use GitHub's **Private Vulnerability Reporting** ([Security → Report a vulnerability](https://github.com/NikitaAndriesh/gearpulse/security/advisories/new)) on this repository.
3. Include:
   - Affected GearPulse version and Windows version
   - Steps to reproduce or minimal proof-of-concept
   - Potential impact

We will acknowledge receipt and work on a fix as quickly as possible.
