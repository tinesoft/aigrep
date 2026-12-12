# aigrep

Search, read and resume past AI coding sessions across multiple AI harnesses (Claude Code, Codex
CLI, Cursor, Copilot, opencode, Aider, Kiro, Zed and 11 more), from one terminal UI. It ships two
binaries, `aigrep` and its short alias `aig`.

```sh
cargo install aigrep
aig                 # the TUI
aig "rate limit"    # headless: print the hits
```

aigrep is read-only (it never writes to a harness's store), local-only, and redacts secrets
before they reach its index. See the [project README](https://github.com/tinesoft/aigrep#readme)
for screenshots, every supported harness, the keys and the headless options.
