# 24: App icons, README and CONTRIBUTING, ready for release

**What to build:** aig is ready for its first public release: proper icons, a README with screenshots and a demo GIF, contributor docs, and the first manual release run.

See the [aigrep v1 spec](../../aigrep/spec.md).

**Blocked by:** 15, 16, 17, 18, 19, 20, 21, 22

**Status:** ready-for-agent

- [ ] Logo sheet exported to `.ico`, `.icns` and PNGs; exe icon build step, MSI icon entries and bundle metadata restored from aikill
- [ ] Root README with screenshots and a demo GIF (release archives pick it up), and CONTRIBUTING
- [ ] The first release (1.0.0) runs manually (`workflow_dispatch` + `first_release`) before the npm token expires (~2027-01-09), then npm switches to trusted publishing; `npx aigrep` verified end to end on macOS, Linux and Windows
