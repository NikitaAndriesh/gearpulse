# Releasing GearPulse & Auto-Updater Setup

GearPulse uses `tauri-plugin-updater` v2 with signed installers and a static `latest.json` manifest hosted on GitHub Releases.

Local builds (`npx tauri build` or `npm run tauri dev`) use only [src-tauri/tauri.conf.json](../src-tauri/tauri.conf.json) and do **not** require any signing keys. Release builds merge [src-tauri/tauri.release.conf.json](../src-tauri/tauri.release.conf.json) via `--config src-tauri/tauri.release.conf.json`, which enables `bundle.createUpdaterArtifacts` and configures the updater endpoint and public key.

---

## One-Time Repository & Key Setup

### 1. Generate a Tauri signing keypair

Run this locally on your maintainer machine (never commit the private key):

```powershell
npx tauri signer generate -w ~/.tauri/gearpulse.key
```

This creates:
- Private key: `~/.tauri/gearpulse.key` (keep this safe and backed up — if lost, existing installs cannot verify future updates)
- Public key: `~/.tauri/gearpulse.key.pub` (safe to commit to `tauri.release.conf.json`)

You will be prompted for an optional key password; record it if you set one.

### 2. Configure `src-tauri/tauri.release.conf.json`

Replace the empty `pubkey` placeholder and the `{{OWNER}}` repository owner placeholder in [src-tauri/tauri.release.conf.json](../src-tauri/tauri.release.conf.json):

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "bundle": {
    "createUpdaterArtifacts": true
  },
  "plugins": {
    "updater": {
      "pubkey": "<paste contents of ~/.tauri/gearpulse.key.pub>",
      "endpoints": [
        "https://github.com/<your-github-owner>/gearpulse/releases/latest/download/latest.json"
      ]
    }
  }
}
```

> **Note:** `pubkey` must be the public key string itself, not a file path.

### 3. Add GitHub Actions repository secrets

In your GitHub repository under **Settings → Secrets and variables → Actions**, add:

| Secret | Value |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Full contents of `~/.tauri/gearpulse.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password you entered during `tauri signer generate` (or empty string if none) |

Never print, commit, or share `TAURI_SIGNING_PRIVATE_KEY`.

---

## Cutting a Release

1. Update the version consistently in:
   - `package.json` (`version`)
   - `src-tauri/Cargo.toml` (`[package].version`)
   - `src-tauri/tauri.conf.json` (`version`)
   - `CHANGELOG.md`
2. Verify tests and builds locally:
   ```powershell
   npm run build
   node --test src/update/updater-logic.test.ts
   cd src-tauri; cargo check --release
   ```
3. Commit the version bump, create an annotated tag matching `v*`, and push:
   ```powershell
   git tag -a v0.2.0 -m "GearPulse v0.2.0"
   git push origin main --follow-tags
   ```
4. The [Release workflow](../.github/workflows/release.yml) runs `tauri-apps/tauri-action` with:
   - `--config src-tauri/tauri.release.conf.json`
   - `includeUpdaterJson: true`
   - `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
5. Open the created **draft** release on GitHub, verify the uploaded installer, `.sig` signature file, and `latest.json`, edit release notes if needed, and publish the release.

---

## Local Release Build Testing (Optional)

To test building signed updater artifacts locally without publishing:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$HOME\.tauri\gearpulse.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<your-password>"
npx tauri build --config src-tauri/tauri.release.conf.json
```

Plain `npx tauri build` (without `--config src-tauri/tauri.release.conf.json`) remains unsigned and requires no environment variables.
