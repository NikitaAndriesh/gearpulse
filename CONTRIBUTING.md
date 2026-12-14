# Contributing to GearPulse

Thank you for your interest in contributing to **GearPulse**! Whether you are reporting a bug, requesting support for a new peripheral, or submitting a pull request, your help is appreciated.

Please also review our [Code of Conduct](CODE_OF_CONDUCT.md) before participating.

## Ways to Contribute

- **Report a bug or crash:** Open an issue using the [Bug Report](.github/ISSUE_TEMPLATE/bug_report.yml) or [Crash Report](.github/ISSUE_TEMPLATE/crash_report.yml) templates, or use **Settings → Advanced → Send feedback** inside GearPulse.
- **Request device support:** Generate a **privacy-masked HID support report** inside GearPulse (**Settings → Advanced → Diagnostics**) and submit it with the [Device Support Request](.github/ISSUE_TEMPLATE/device_request.yml) template.
- **Suggest an idea:** Start a thread in [GitHub Discussions](https://github.com/NikitaAndriesh/gearpulse/discussions) or open a [Feature Request](.github/ISSUE_TEMPLATE/feature_request.yml).
- **Submit code or docs:** Fork the repository, create a feature branch from `main`, and open a pull request using [the PR template](.github/pull_request_template.md).

## Development Setup

### Prerequisites (Windows 10/11 x64)
- **Node.js 20+** (CI uses **Node.js 24**) and `npm`
- **Rust stable** (`x86_64-pc-windows-msvc`) via [rustup](https://rustup.rs/)
- **Microsoft C++ Build Tools** with the Windows SDK
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11)

### Local Commands

```powershell
# Install frontend dependencies
npm install

# Run the desktop app with hot reload
npm run tauri dev

# Type-check and build the frontend
npm run build

# Run TypeScript unit tests (Node 22+ native type stripping)
$tsTests = Get-ChildItem src -Recurse -Include "*.test.ts","*.test.tsx" | ForEach-Object { $_.FullName }
node --experimental-strip-types --test $tsTests

# Run Rust library unit & protocol tests
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

## Code & Architecture Guidelines

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for a module-by-module overview.

- **Keep it native & sidecar-free:** All hardware protocols live in Rust (`src-tauri/src/`) using `hidapi`, `windows-sys`, and `windows` WinRT APIs. Do not introduce external `.exe` sidecars or bundle third-party kernel drivers.
- **No telemetry:** Never add analytics, background crash uploaders, or unsolicited network calls to the runtime application (see [docs/PRIVACY.md](docs/PRIVACY.md)).
- **Strict TypeScript:** Follow `strict` and `noUncheckedIndexedAccess` rules (`no any`, `@ts-ignore`, or non-null `!`).
- **Safety invariants:** Keep HID++ receiver locking (`drivers/hidpp_io.rs`), left-click modifier guards & Capture-All escape hatches (`input_remap`), and `hidhide_journal.json` rollback (`drivers/gamepad_remap`) intact.
- **Upstream attribution:** When porting device drivers or protocol definitions from OpenMouse, HeadsetControl, or Wireless-Device-Battery-Monitor, preserve attribution and license compatibility (`AGPL-3.0-or-later` / `GPL-3.0`).
- **Verify before opening a PR:** Ensure `npm run build`, the TypeScript test suite, and `cargo test --manifest-path src-tauri/Cargo.toml --lib` pass cleanly.

## License

By contributing to GearPulse, you agree that your contributions will be licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** as described in [LICENSE](LICENSE).
