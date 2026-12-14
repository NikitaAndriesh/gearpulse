# GearPulse Privacy & Feedback Policy

GearPulse is built to run locally on your Windows PC. It contains **no telemetry**, **no analytics**, **no background crash uploader**, and **no embedded GitHub API tokens or secrets**.

## What Stays Strictly Local

All device readings, preferences, and logs remain on your machine:

- **Application settings, device aliases, headset state presets, and battery history**: stored in your local app data directory (`app_data_dir`).
- **Crash acknowledgment state** (`feedback_crash_ack.json`): stored in `app_data_dir` so GearPulse only prompts once per new crash entry.
- **Panic crash log** (`%TEMP%\gearpulse-crash.log`): written locally by the Rust panic hook if GearPulse exits unexpectedly.

## How Feedback & Crash Reporting Works

1. **Nothing is sent automatically.** Even after a crash, GearPulse never transmits logs or device info on its own.
2. **Full preview before anything leaves.** Whether you open **Send feedback** from Settings, from the taskbar panel, or from the startup crash prompt (**Preview & send**), GearPulse shows you the exact text that will be placed into the GitHub issue form.
3. **Opt-in diagnostics & devices.** You control whether detected devices and system diagnostics (OS version, architecture, recent error lines) are included.
4. **Browser submission.** Clicking **Open on GitHub** opens a pre-filled `github.com/.../issues/new` URL in your default web browser. Nothing is submitted until you review the form on GitHub and press **Submit new issue** yourself.

## Automatic Redaction

Before displaying the preview or building the GitHub URL, GearPulse strips or redacts potentially identifying local details in both the Rust backend and the frontend:

- **User profile paths & names**: Windows and Unix home paths (for example `C:\Users\<name>\...`, `c:/users/<name>/...`, `/home/<name>/...`, `/Users/<name>/...`) are replaced with `<REDACTED>`.
- **OS HID/USB device instance paths**: raw Windows device paths (`\\?\hid#...`, `\\?\usb#...`, `\\?\bth...`) are replaced with `<REDACTED_DEVICE_PATH>`.
- **Hardware serial numbers**: serial fields are omitted or masked (`**** (masked)` / `<REDACTED>`).
- **Custom device nicknames**: when a physical model name is recorded in `deviceModels`, GearPulse prefers the hardware model name over a custom user-set alias.
- **Token-like strings**: GitHub personal access tokens (`ghp_...`, `github_pat_...`, etc.) are replaced with `<REDACTED_TOKEN>`.

## URL Length Limit

To remain compatible with browsers and GitHub's issue form URL limits, GearPulse keeps the generated URL under **7,000 characters**. If a crash trace or error log is longer, GearPulse truncates the log with an explicit notice in the preview so you can see exactly what was trimmed.

## Third-Party Processing

Once you click **Open on GitHub** and submit an issue or discussion in your browser, the text you chose to publish is governed by [GitHub's Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
