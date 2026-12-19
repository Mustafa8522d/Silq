## Summary

<!-- What changed and why? -->

## Before and after

<!-- Observable behavior before and after this change (attach screenshots or clips for UI/shader changes). -->

## Verification

- [ ] `npx tsc --noEmit` passes
- [ ] `npm run build` passes
- [ ] `RUSTFLAGS="-D warnings" cargo check --manifest-path src-tauri/Cargo.toml` passes with zero warnings
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` passes
- [ ] WGSL and WebGL2 shaders stay in parity (if rendering/uniforms changed)

<!-- Windows build, DPI setup, GPU encoder tested: -->

## Authorship

Select one (see [CONTRIBUTING.md](CONTRIBUTING.md)):

- [ ] Human-authored
- [ ] Hybrid (human + coding agent)
- [ ] Autonomous agent-authored (human-reviewed)

<!-- If Hybrid or Autonomous agent-authored, note the tool/model and what you verified directly. -->
