## Summary

<!-- Briefly describe what this PR changes and why. -->

## Changes

- 

## Verification

- [ ] `npm run build` passes (`tsc --noEmit && vite build`)
- [ ] Frontend unit tests pass (`node --experimental-strip-types --test ...`)
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml --lib` passes
- [ ] Tested on real hardware (if applicable): <!-- device model & connection type -->

## Checklist

- [ ] No external sidecar executables, bundled kernel drivers, or telemetry added
- [ ] Input remap / capture-all / ViGEm / HidHide safety invariants preserved (if touched)
- [ ] Upstream attribution and license headers preserved (`AGPL-3.0-or-later` / `GPL-3.0`)
- [ ] Documentation / `CHANGELOG.md` updated if needed
