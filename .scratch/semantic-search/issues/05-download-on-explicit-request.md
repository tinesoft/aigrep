# 05: Download the model on explicit request

**What to build:** `aigrep index --semantic` states the model, size and host, asks, downloads, verifies and installs it, then embeds the Index. `--semantic-model multilingual` picks the other model, `--no-semantic` removes everything, and nothing else in aigrep can reach the network.

See the [semantic search spec](../spec.md), "Model and runtime", "Surfaces", and [ADR 0004](../../../docs/adr/0004-semantic-search-downloads-its-model-on-explicit-request.md).

**Blocked by:** 03, 11

**Status:** resolved

- [x] Prompt names model, size and host; `--yes` for scripts; no TTY and no `--yes` refuses
- [x] `ureq` + rustls; follows the GitHub redirect; temp file, sha256 check, atomic move; a bad checksum keeps nothing
- [x] Model kept in the data dir even with `[index] location = "cache"`
- [x] English by default; `--semantic-model multilingual`; switching deletes the old model and every vector
- [x] A newer pinned model is announced and asks again; never fetched silently
- [x] `--no-semantic` deletes model and vectors; `--rebuild` keeps semantic on and recomputes without downloading
- [x] Tests against a local HTTP server (good, corrupt, redirect); a test runs every other command with networking denied

## Comments

**Implemented (branch from `feat/semantic-search`).** Built and tested against the manifest URLs and
a local HTTP server only. **Ticket 11 hasn't uploaded the assets yet (the `semantic-models-v1`
release doesn't exist), so a real end-to-end download from GitHub can only be checked after 11:**
run `aigrep index --semantic` (and `--semantic-model multilingual`) once the assets are up, and
check the redirect to the asset host, the sha256 and the install.

- **Manifest**: `tools/scripts/semantic-models.json` moved to `crates/aigrep-core/semantic-models.json`
  (`include_str!`, so `cargo package` ships it; the script's `manifestPath`, CONTRIBUTING and
  THIRD_PARTY_NOTICES point at the new path). `semantic::Pinned::builtin()` parses it;
  `builtin_threshold` now reads it, so the hand-kept `THRESHOLDS` table is gone.
  `AIGREP_SEMANTIC_MODELS=<file>` replaces it (tests only: they serve tiny models locally; debug builds only, since review P4).
- **Download** (`crates/aigrep/src/download.rs`, CLI crate only, so `aigrep-core` and `aigrep-mcp`
  have no HTTP client code path): `ureq` 3.6 with `rustls-no-provider` + `rustls-webpki-roots`,
  rustls 0.23 on **ring** (not aws-lc-rs: no heavier C build on the five release targets; rustls
  marks ring's provider deprecated for lacking post-quantum key exchange, allowed with a comment,
  since the asset is public and checked against its pinned sha256). Follows redirects (max 10),
  streams into `<semantic dir>/.download-XXXX`, size-limited to the pinned size, sha256 checked,
  then `install` unpacks into `.install-XXXX` and renames it into place. Any failure keeps
  nothing, and the model installed before stays.
- **Choice**: `--semantic-model english|multilingual|<path>`; without it, the installed model stays
  (a pinned one is checked for a newer version), else `english`. A name that is neither a pinned
  model nor an existing path exits 2. A model counts as current when every pinned file's sha256
  matches the installed one (`PinnedModel::is_installed_as`).
- **Vectors**: `install_semantic_model` deletes every vector unless the model before had the very
  same id and files (a newer version with the same id would otherwise mix vectors).
  `Aigrep::remove_semantic_model` deletes the model folder and every vector (`--no-semantic`).
- **Newer pinned model**: `index`, `index --rebuild` and headless `--mode semantic` say so on stderr;
  `index --semantic` announces it and asks again; nothing is fetched without consent.
- **`--rebuild`** with a model installed re-embeds after rebuilding, never downloads.
- **No-network guard**: `crates/aigrep/tests/no_network.rs` runs every CLI command except the
  download in `unshare -rn` (a network namespace without even loopback), with a positive control
  (the download fails in it). `crates/aigrep-mcp/tests/cli.rs` does the same for the MCP server.
  Both skip (with a message) where unprivileged user namespaces are off — notably GitHub's Ubuntu
  24.04 runners restrict them via AppArmor, so in CI this guard may only print "skipped"; it ran
  here. The TUI isn't run in the sandbox (no download path in it).
- **Binary growth** from ureq + rustls (ring) + webpki-roots, release `aigrep` (lto, strip),
  aarch64 Linux only: 10,506,888 → 12,014,376 bytes (+1.5 MB raw); `xz -9`: 3,384,280 →
  4,037,508 (**+0.65 MB xz**). With candle's +0.80 MB xz (ticket 03) semantic search adds about
  1.45 MB xz in all, over the spec's ~1.2 MB estimate. The other four targets weren't measured.
