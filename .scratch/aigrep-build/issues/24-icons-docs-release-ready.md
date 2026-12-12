# 24: App icons, README and CONTRIBUTING, ready for release

**What to build:** aig is ready for its first public release: proper icons, a README with screenshots and a demo GIF, contributor docs, and the first manual release run.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 15, 16, 17, 18, 19, 20, 21, 22

**Status:** ready-for-human

- [x] Logo sheet exported to `.ico`, `.icns` and PNGs; exe icon build step, MSI icon entries and bundle metadata restored from aikill
- [x] Root README with screenshots and a demo GIF (release archives pick it up), and CONTRIBUTING
- [ ] The first release (1.0.0) runs manually (`workflow_dispatch` + `first_release`) before the npm token expires (~2027-01-09), then npm switches to trusted publishing; `npx aigrep` verified end to end on macOS, Linux and Windows

## Comments

- Boxes 1–2 are done (branch `ticket/24-docs`). Icons: `node tools/scripts/export-icons.mjs` renders the logo
  sheet's vector mark (dark variant on a #101013 rounded tile) to `assets/icons/{32,128,256,512}x*.png`,
  `icon.ico` (16–256) and `icon.icns` (16–1024), copies the ico to `crates/aigrep/wix/icon.ico`; `build.rs`
  (winres) embeds it in the exe, `main.wxs` has the `ProductICO`/`ARPPRODUCTICON` pair again, and
  `[package.metadata.bundle]` is back in `crates/aigrep/Cargo.toml`. Docs: root `README.md` (tagline, demo GIF,
  six screenshots, harness table, install, keys, headless, config) and `CONTRIBUTING.md`. The screenshots and GIF
  are drawn by the real TUI on the test fixtures (`crates/aigrep/tests/readme_media.rs`, an ignored test, via
  `node tools/scripts/render-media.mjs`). `crates/aigrep/tests/release_assets.rs` guards all of it.
  Not verified here: the Windows exe icon (winres only runs on a Windows target) and the MSI build.
- Box 3 awaits the maintainer: the first 1.0.0 release run (`workflow_dispatch` + `first_release`) before the npm
  token expires (~2027-01-09), the switch to npm trusted publishing, and `npx aigrep` checked end to end on macOS,
  Linux and Windows. Nothing was triggered, published or pushed.
