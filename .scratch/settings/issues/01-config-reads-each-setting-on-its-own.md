# 01: Config reads each setting on its own

**What to build:** a hand-edited `config.toml` with one bad value no longer resets everything. That one setting falls back to its default and every other key still applies. Only a file that isn't valid TOML at all reads as the defaults. Saving still writes in place, keeps comments and unknown keys, and still refuses to write over a file it couldn't parse. This is the prefactor the Settings screen saves through. See the [Settings spec](../spec.md), story 26 and "Config file".

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] An invalid theme, accent, search mode or other typed value reads as that setting's default, while the file's other keys still load.
- [ ] A file that isn't valid TOML still reads as all defaults, and saving still refuses to overwrite it.
- [ ] Saving after loading a file with one bad value keeps the user's comments and unknown keys.
- [ ] A setting left at its default isn't written to the file.
- [ ] Tested through the core's config interface (seam 1), following the existing round-trip tests.
