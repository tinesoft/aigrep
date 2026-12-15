<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/aigrep-tagline-dark.svg">
  <img alt="aigrep: search everything you ever asked your AI agents" src="assets/images/aigrep-tagline.svg" width="600">
</picture>

[![CI](https://github.com/tinesoft/aigrep/actions/workflows/ci.yml/badge.svg)](https://github.com/tinesoft/aigrep/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Crates.io](https://img.shields.io/crates/v/aigrep.svg)](https://crates.io/crates/aigrep)
[![npm](https://img.shields.io/npm/v/aigrep.svg)](https://www.npmjs.com/package/aigrep)

</div>

Search, read and resume your past AI coding sessions, across every harness on your machine (Claude
Code, Codex CLI, Cursor, Copilot, opencode, Aider, Kiro, Zed and 11 more), from one terminal UI.

```sh
npx @aigrep/cli
```

aigrep (short alias `aig`) indexes every session it finds into one local, redacted index. Search
them with free text and facets, read any transcript, then `cd` into its project or resume it in
the harness it came from.

---

<div align="center">

![aigrep demo: a search, the hits, the transcript reader and each layout](assets/images/aigrep-demo.gif)
<br><em>Tip: the screenshots use the default dark theme; install
[JetBrains Mono](https://github.com/jetbrains/jetbrainsmono) for the closest look.</em>

</div>

---

## Features

- 🗂️ **19 harnesses, one index.** Every session of every supported harness, found in its own store
  and format (JSONL transcripts, SQLite databases, Markdown histories).
- 🔍 **Search with facets.** Free text in three match modes (literal, regex, fuzzy, switched with
  `tab`) plus facets: `harness:cla,cdx`, `role:user`, `after:30d`, `before:2026-11-01`,
  `project:billing`, `branch:main`, `model:opus`. Prefix a facet with `-` to exclude it.
- 🪟 **Four layouts.** Results grouped by harness, project or day (`1`), a split view with facets,
  hits and a live transcript (`2`), a harness › project › session tree (`3`) and a timeline by
  day (`4`). Plus `S` for the table of sources, `s` for settings, and `:` for a palette of every
  command.
- 📖 **A transcript reader** that jumps between hits with `n`/`N`.
- ⚡ **Act on a hit.** `enter` cds your shell into its project when aig exits, `r` resumes the
  session in its own harness, `e` opens the project in your editor, `w` in a new terminal pane
  (tmux, zellij, Windows Terminal, WezTerm), and `y`/`c`/`p`/`x` copy the path, the nearest code
  block, the prompt, or export the session to Markdown.
- 🤖 **Headless mode.** The same search as plain text or JSON lines, for scripts.
- 🔒 **Safe by default.** Read-only (it never writes to a harness store), local-only (no network),
  and every API key, token and password is redacted before it reaches the index. `R` reveals one
  on demand.
- 🔄 **Live.** The index updates while you browse; only changed store files are read again.
- 🎨 Dark and light themes, three accents, mouse support, Linux, macOS and Windows.

## Screenshots

| Results, grouped by harness                  | Split: facets, hits and a live transcript              |
| -------------------------------------------- | ------------------------------------------------------ |
| ![Results](assets/images/screen-results.png) | ![Split](assets/images/screen-split.png)               |
| **Transcript reader**                        | **Tree: harness › project › session**                  |
| ![Reader](assets/images/screen-reader.png)   | ![Tree](assets/images/screen-tree.png)                 |
| **Sources: every harness, store and status** | **Light theme**                                        |
| ![Sources](assets/images/screen-sources.png) | ![Light theme](assets/images/screen-results-light.png) |

More: the [start screen](assets/images/screen-start.png) and the
[timeline](assets/images/screen-timeline.png).

## Supported harnesses

Each harness has a 3-letter code, used in facets (`harness:cla`) and `--harness`. Support says how
completely aigrep reads its sessions: **full** (a documented or stable format), **partial** (some
fields or stores are missing, or the format is private and changes often) or **experimental**
(reverse-engineered).

| Code  | Harness         | Support      | Resume                                                  |
| ----- | --------------- | ------------ | ------------------------------------------------------- |
| `cla` | Claude Code     | full         | `claude --resume <id>`                                  |
| `cdx` | Codex CLI       | full         | `codex resume <id>`                                     |
| `agy` | Antigravity     | partial      | `agy --conversation <id>` (CLI sessions)                |
| `cpc` | Copilot CLI     | full         | `copilot --resume <id>`                                 |
| `cpv` | Copilot VS Code | partial      | no resume by id                                         |
| `grk` | Grok Build      | full         | `grok --resume <id>`                                    |
| `vib` | Vibe            | partial      | `vibe --resume <id>`                                    |
| `cur` | Cursor          | partial      | `agent --resume <id>` (CLI sessions)                    |
| `dvn` | Devin           | experimental | `devin -r <id>`                                         |
| `kir` | Kiro            | partial      | `kiro-cli chat --resume-id <id>` (CLI sessions)         |
| `zed` | Zed             | partial      | no resume by id                                         |
| `opc` | opencode        | full         | `opencode --session <id>`                               |
| `aid` | Aider           | partial      | `aider --restore-chat-history` (the whole history file) |
| `cln` | Cline           | partial      | `cline --id <id>`                                       |
| `fdr` | Factory Droid   | experimental | `droid --resume <id>`                                   |
| `qwn` | Qwen Code       | full         | `qwen --resume <id>`                                    |
| `kil` | Kilo Code       | full         | `kilo -s <id>`                                          |
| `gse` | goose           | partial      | `goose session --resume --session-id <id>`              |
| `cnt` | Continue        | partial      | no resume by id                                         |

`aig sources` prints where each store lives on your machine, how many sessions it holds and when it
was last indexed.

---

## Installation

<details>
<summary><strong>npm (all platforms, no install)</strong></summary>

```sh
npx @aigrep/cli
```

Or install it globally, which gives you both `aigrep` and `aig`:

```sh
npm install -g @aigrep/cli
```

</details>

<details>
<summary><strong>Linux / macOS</strong></summary>

```sh
curl -fsSL https://raw.githubusercontent.com/tinesoft/aigrep/main/install.sh | sh
```

Pass `--version` to pin a release, or `--to <dir>` to choose where the binaries go:

```sh
curl -fsSL https://raw.githubusercontent.com/tinesoft/aigrep/main/install.sh | sh -s -- --version 1.0.0
```

</details>

<details>
<summary><strong>Windows</strong></summary>

**Option 1: MSI installer (recommended).** Download `aigrep-*-x86_64-pc-windows-msvc.msi` from the
[Releases page](https://github.com/tinesoft/aigrep/releases) and run it. It adds `aigrep` and `aig`
to your `PATH` and appears in Add/Remove Programs.

Silent install:

```powershell
msiexec /i aigrep-*-x86_64-pc-windows-msvc.msi /quiet /norestart
```

**Option 2: ZIP.** Download `aigrep-*-x86_64-pc-windows-msvc.zip`, then in PowerShell:

```powershell
Expand-Archive aigrep-*-x86_64-pc-windows-msvc.zip -DestinationPath aigrep
Move-Item aigrep\*\aig*.exe "$env:USERPROFILE\.cargo\bin\"
```

</details>

<details>
<summary><strong>GitHub Releases (all platforms)</strong></summary>

Download the archive for your platform from the
[Releases page](https://github.com/tinesoft/aigrep/releases), extract it, and put `aigrep` and `aig`
on your `PATH`.

| Platform            | Archive                                     |
| ------------------- | ------------------------------------------- |
| Linux x86_64        | `aigrep-*-x86_64-unknown-linux-gnu.tar.gz`  |
| Linux aarch64       | `aigrep-*-aarch64-unknown-linux-gnu.tar.gz` |
| macOS Intel         | `aigrep-*-x86_64-apple-darwin.tar.gz`       |
| macOS Apple Silicon | `aigrep-*-aarch64-apple-darwin.tar.gz`      |
| Windows x86_64      | `aigrep-*-x86_64-pc-windows-msvc.zip`       |

</details>

<details>
<summary><strong>Verifying release provenance</strong></summary>

Every release archive carries a
[GitHub Artifact Attestation](https://docs.github.com/en/actions/security-guides/using-artifact-attestations-to-establish-provenance-for-builds)
proving it was built by this repo's `release.yml` from the tagged commit:

```sh
gh attestation verify aigrep-v1.0.0-x86_64-unknown-linux-gnu.tar.gz --owner tinesoft
```

</details>

<details>
<summary><strong>Cargo</strong></summary>

```sh
cargo install aigrep
```

</details>

<details>
<summary><strong>Build from source</strong></summary>

```sh
git clone https://github.com/tinesoft/aigrep.git
cd aigrep
cargo build --release -p aigrep
# Binaries: dist/target/release/aigrep and dist/target/release/aig
```

</details>

---

## Usage

Run with no arguments to open the TUI. The first run builds the index while you watch; later runs
only read the store files that changed, in the background, while you search.

```sh
aig
```

### `cd` on exit

`enter` on a hit cds your shell into the session's project when aig exits. A program can't change
its parent shell's directory, so this needs a small shell hook. Add one line to your shell's rc
file (aig offers to do it for you the first time you press `enter`):

```sh
eval "$(aig init zsh)"                           # ~/.zshrc (bash: aig init bash)
aig init fish | source                           # ~/.config/fish/config.fish
Invoke-Expression (& aig init pwsh | Out-String) # PowerShell $PROFILE
```

No hook? Change what `enter` does in Settings (`s`, **enter does**), saved as `[actions] on_enter`
in `config.toml`:

- `cd` (cd on exit, the default): the above.
- `copy` (copy path): copy the project path and keep aig open.
- `print` (print path): exit and print the project path on stdout, alone, so `cd "$(aig)"` works.

### Keys

| Key            | Action                                        |
| -------------- | --------------------------------------------- |
| `/`            | focus the query                               |
| `tab`          | match mode: literal → regex → fuzzy           |
| `ctrl-u`       | clear the query                               |
| `f`            | facets                                        |
| `1`–`4`        | results · split · tree · timeline             |
| `S`            | sources                                       |
| `s`            | settings, each change saved to `config.toml`  |
| `j`/`k` `↑↓`   | move                                          |
| `h`/`l`        | collapse / expand                             |
| `n`/`N`        | next / previous hit                           |
| `g`            | group by harness · project · day · none       |
| `o`            | sort by relevance · newest · oldest           |
| `v` / `space`  | open the transcript                           |
| `enter`        | cd into the project on exit (or copy / print) |
| `r`            | resume the session in its harness             |
| `e`            | open the project in your editor               |
| `w`            | open the project in a new terminal pane       |
| `y`            | copy the project path                         |
| `c`            | copy the nearest code block                   |
| `p`            | copy the prompt                               |
| `x`            | export the session to Markdown                |
| `R`            | reveal a redacted secret (re-reads the store) |
| `t` / `A`      | dark / light theme · cycle accent             |
| `:` or `` ` `` | command palette: every command by name        |
| `H`            | back to the start screen                      |
| `ctrl-s`       | save the search                               |
| `?`            | help · `esc` back · `q` quit                  |

Every row, tab, facet and hint is clickable too.

### Headless

Give a query to print the hits instead of opening the TUI. Facets work as in the TUI, and any
invalid token exits with status 2.

```sh
$ aig "rate limit"
cla · Claude Code · 5 hits · 3 sessions
  2026-11-02 14:09  /tmp/demo  ⎇ main  11111111  3 hits
    ▸ Why does the API client keep failing with a Rate Limit error?
    ◇ The client retries without backoff, so the rate limit trips.
    ▸ /compact keep rate limit notes
  ...

5 hits · 3 sessions
```

```sh
aig "rate limit" --harness cla,cdx --after 30d     # same as: aig "rate limit harness:cla,cdx after:30d"
aig 'panic!\(.*\)' --mode regex --role agent
aig "retry" --json | jq -r .source_path            # one JSON line per hit
aig --file src/auth.rs                             # every session that touched a file
aig sources                                        # every harness, its stores and status
aig index --rebuild                                # rebuild the index from scratch
```

Run `aig --help` for every option. `aig mcp` and `aig index --semantic` (semantic search) are
planned for v1.1.

### Configuration and data

- `~/.aigrep/config.toml` keeps the settings (change them in Settings, `s`, which shows the
  matching lines of the file), saved and recent searches, plus two settings you may edit by hand:

    ```toml
    editor = "code"                         # `e` uses this before $VISUAL / $EDITOR
    project_roots = ["~/code", "~/work"]    # where to look for project-local stores (Aider)
    ```

- The index lives in your platform's data directory (`~/.local/share/aigrep` on Linux,
  `~/Library/Application Support/aigrep` on macOS, `%APPDATA%\aigrep` on Windows).
- `AIGREP_HOME=<dir>` moves both the config and the index into `<dir>`.

---

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the development setup, the
tests, adding a harness, and the commit conventions.

## License

[MIT](LICENSE) © 2026 Tine Kondo

The secret-redaction rules adapt regexes from gitleaks and ripsecrets (both MIT): see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
