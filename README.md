<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/aigrep-tagline-dark.svg">
  <img alt="aigrep: search everything you ever asked your AI agents" src="assets/images/aigrep-tagline.svg" width="600">
</picture>

[![CI](https://github.com/tinesoft/aigrep/actions/workflows/ci.yml/badge.svg)](https://github.com/tinesoft/aigrep/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Crates.io](https://img.shields.io/crates/v/aigrep.svg)](https://crates.io/crates/aigrep)
[![npm](https://img.shields.io/npm/v/@aigrep/cli.svg)](https://www.npmjs.com/package/@aigrep/cli)

</div>

Search, read and resume your past AI coding sessions, across every harness on your machine (Claude
Code, Codex CLI, Cursor, Copilot, opencode, Aider, Kiro, Zed and 11 more), from one terminal UI.

```sh
npx @aigrep/cli
```

aigrep indexes every session it finds into one local, redacted index. Search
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
  `tab`), plus [semantic](#semantic-search) once you turn it on, and facets: `harness:cla,cdx`, `role:user`, `after:30d`, `before:2026-11-01`,
  `project:billing`, `branch:main`, `model:opus`, `removed:no`. Prefix a facet with `-` to exclude it.
- 🪟 **Four layouts.** Results grouped by harness, project or day (`1`), a split view with facets,
  hits and a live transcript (`2`), a harness › project › session tree (`3`) and a timeline by
  day (`4`). Plus `S` for the table of sources, `s` for settings, and `:` for a palette of every
  command.
- 📖 **A transcript reader** that jumps between hits with `n`/`N`.
- ⚡ **Act on a hit.** `enter` cds your shell into its project when aigrep exits, `r` resumes the
  session in its own harness, `e` opens the project in your editor, `w` in a new terminal pane
  (tmux, zellij, Windows Terminal, WezTerm), and `y`/`c`/`p`/`x` copy the path, the nearest code
  block, the prompt, or export the session to Markdown.
- 🤖 **Headless mode.** The same search as plain text or JSON lines, for scripts.
- 🧠 **An MCP server.** `npx @aigrep/mcp` lets your AI coding tools search and read your past
  sessions too, read-only: see [Use it from your agent](#use-it-from-your-agent).
- 🔒 **Safe by default.** Read-only (it never writes to a harness store), local-only (aigrep never
  uses the network, except when you run `aigrep index --semantic` and confirm the model download),
  and every API key, token and password is redacted before it reaches the index. `R` reveals one
  on demand.
- 🔄 **Live.** The index updates while you browse; only changed store files are read again.
- 🗄️ **Outlives your harness's clean-up.** Claude Code, for one, deletes transcripts after 30 days
  by default; aigrep keeps those sessions searchable: see [Removed sessions](#removed-sessions).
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

`aigrep sources` prints where each store lives on your machine, how many sessions it holds and when it
was last indexed.

---

## Installation

<details>
<summary><strong>npm (all platforms, no install)</strong></summary>

```sh
npx @aigrep/cli
```

Or install it globally:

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
[Releases page](https://github.com/tinesoft/aigrep/releases) and run it. It adds `aigrep` to your
`PATH` and appears in Add/Remove Programs.

Silent install:

```powershell
msiexec /i aigrep-*-x86_64-pc-windows-msvc.msi /quiet /norestart
```

**Option 2: ZIP.** Download `aigrep-*-x86_64-pc-windows-msvc.zip`, then in PowerShell:

```powershell
Expand-Archive aigrep-*-x86_64-pc-windows-msvc.zip -DestinationPath aigrep
Move-Item aigrep\*\aigrep.exe "$env:USERPROFILE\.cargo\bin\"
```

</details>

<details>
<summary><strong>GitHub Releases (all platforms)</strong></summary>

Download the archive for your platform from the
[Releases page](https://github.com/tinesoft/aigrep/releases), extract it, and put `aigrep` on
your `PATH`.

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
# Binary: dist/target/release/aigrep
```

</details>

---

## Usage

Run with no arguments to open the TUI. The first run builds the index while you watch; later runs
only read the store files that changed, in the background, while you search.

```sh
aigrep
```

### `cd` on exit

`enter` on a hit cds your shell into the session's project when aigrep exits. A program can't change
its parent shell's directory, so this needs a small shell hook. Add one line to your shell's rc
file (aigrep offers to do it for you the first time you press `enter`):

```sh
eval "$(aigrep init zsh)"                           # ~/.zshrc (bash: aigrep init bash)
aigrep init fish | source                           # ~/.config/fish/config.fish
Invoke-Expression (& aigrep init pwsh | Out-String) # PowerShell $PROFILE
```

No hook? Change what `enter` does in Settings (`s`, **enter does**), saved as `[actions] on_enter`
in `config.toml`:

- `cd` (cd on exit, the default): the above.
- `copy` (copy path): copy the project path and keep aigrep open.
- `print` (print path): exit and print the project path on stdout, alone, so `cd "$(aigrep)"` works.

### Keys

| Key            | Action                                         |
| -------------- | ---------------------------------------------- |
| `/`            | focus the query                                |
| `tab`          | match mode: literal → regex → fuzzy → semantic |
| `ctrl-u`       | clear the query                                |
| `f`            | facets                                         |
| `1`–`4`        | results · split · tree · timeline              |
| `S`            | sources (`D` there: clean up removed sessions) |
| `s`            | settings, each change saved to `config.toml`   |
| `j`/`k` `↑↓`   | move                                           |
| `h`/`l`        | collapse / expand                              |
| `n`/`N`        | next / previous hit                            |
| `g`            | group by harness · project · day · none        |
| `o`            | sort by relevance · newest · oldest            |
| `v` / `space`  | open the transcript                            |
| `enter`        | cd into the project on exit (or copy / print)  |
| `r`            | resume the session in its harness              |
| `e`            | open the project in your editor                |
| `w`            | open the project in a new terminal pane        |
| `y`            | copy the project path                          |
| `c`            | copy the nearest code block                    |
| `p`            | copy the prompt                                |
| `x`            | export the session to Markdown                 |
| `R`            | reveal a redacted secret (re-reads the store)  |
| `t` / `A`      | dark / light theme · cycle accent              |
| `:` or `` ` `` | command palette: every command by name         |
| `H`            | back to the start screen                       |
| `ctrl-s`       | save the search                                |
| `?`            | help · `esc` back · `q` quit                   |

Every row, tab, facet and hint is clickable too.

### Headless

Give a query to print the hits instead of opening the TUI. Facets work as in the TUI, and any
invalid token exits with status 2.

```sh
$ aigrep "rate limit"
cla · Claude Code · 5 hits · 3 sessions
  2026-11-02 14:09  /tmp/demo  ⎇ main  11111111  3 hits
    ▸ Why does the API client keep failing with a Rate Limit error?
    ◇ The client retries without backoff, so the rate limit trips.
    ▸ /compact keep rate limit notes
  ...

5 hits · 3 sessions
```

```sh
aigrep "rate limit" --harness cla,cdx --after 30d     # same as: aigrep "rate limit harness:cla,cdx after:30d"
aigrep 'panic!\(.*\)' --mode regex --role agent
aigrep "retry" --json | jq -r .source_path            # one JSON line per hit
aigrep --file src/auth.rs                             # every session that touched a file
aigrep sources                                        # every harness, its stores, sessions and status
aigrep index --rebuild                                # rebuild the index from scratch
aigrep index --prune                                  # drop the removed sessions, once you confirm
```

A query of facets only (`removed:yes`) lists no hits here: a script needs some text to search for too.

Run `aigrep --help` for every option. To search from an AI coding tool instead, see
[Use it from your agent](#use-it-from-your-agent).

### Removed sessions

A removed session is one its harness no longer keeps. aigrep keeps it in the index, marked
`⊘ removed`: you can still search, read and export it, but not resume it or reveal its secrets.
`removed:yes` finds only those, `removed:no` leaves them out, and `--json` gives each hit's `removed`.

- **Drop them once** with `D` in Sources (`S`), "Clean up removed sessions" in the palette (`:`), or
  `aigrep index --prune`. Each asks first.
- **Never keep them** with **removed sessions** in Settings (`s`), or in `config.toml`:

    ```toml
    [index]
    removed = "delete"    # default "keep"
    ```

    Settings asks before it drops the ones you have; an edit of the file applies at the next rescan
    without asking.

- **What can't be read isn't removed.** When aigrep can't read a store, or only part of it, it keeps the
  sessions it had from there as they are, and tries again at each rescan.

- **Rebuilds ask first.** A new aigrep version can need to rebuild the index, which can't bring removed
  sessions back, nor those in a store it can't read at that moment. If there are any, aigrep and its
  headless commands (`aigrep index --rebuild` too) offer to export them to Markdown first,
  tool messages in full and secrets redacted.

In scripts, without a terminal, a command that would need such a rebuild exits with status 2 and leaves
the index as it is, and so does `--prune`. `--yes` agrees in advance:

```sh
aigrep "rate limit" --yes                 # rebuilds if needed, even if that drops removed sessions
aigrep index --rebuild --yes
aigrep index --prune --yes
aigrep index --semantic --rebuild --yes   # with --semantic, --yes alone agrees to the download only
```

### Semantic search

Semantic search finds hits by meaning, even when they share no words with your query: "auth token
expired" finds the session where you wrote "the JWT was stale and re-login fixed it". It is off until
you turn it on, because it needs a Semantic model that aigrep doesn't ship:

```sh
aigrep index --semantic                              # asks, then downloads the english model once
aigrep index --semantic --semantic-model multilingual
aigrep index --semantic --yes                        # for scripts: agrees to the download only
aigrep index --no-semantic                           # delete the model and every vector
```

- **Two models.** `english` (the default, [snowflake-arctic-embed-xs](https://huggingface.co/Snowflake/snowflake-arctic-embed-xs),
  46 MB) or `multilingual` (about 100 languages,
  [multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small), 252 MB). aigrep
  shows both sizes and asks before it downloads anything from the project's GitHub releases, then
  checks the file's sha256. Without a terminal and without `--yes`, nothing is downloaded. Switching
  model deletes the old one and recomputes every vector.
- **Offline.** `--semantic-model <path>` uses a model file you fetched yourself (the
  `aigrep-semantic-english-v1.tar` or `aigrep-semantic-multilingual-v1.tar` asset of the
  [`semantic-models-v1` release](https://github.com/tinesoft/aigrep/releases/tag/semantic-models-v1),
  or the folder it unpacks to), without touching the network. Behind a proxy, the download honours
  `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`.
- **Then.** `index --semantic` gives every user and agent message a vector, and new messages get
  one in the background while the TUI runs, on half your cores. `tab` reaches semantic mode in
  the TUI (it searches on `enter` or when you pause typing, and shows at most 200 hits);
  `--mode semantic` works headless, where `--json` adds each hit's `similarity` (0–1). The status
  bar, the start screen and Settings show the model and its coverage while past messages catch
  up. `aigrep index --rebuild` keeps semantic search on and recomputes the vectors without
  downloading.
- **When a newer version** of your model is pinned by an aigrep upgrade, aigrep says so; it is
  downloaded only when you run `aigrep index --semantic` again and confirm.
- Users who never turn it on pay only for a binary about 1.5 MB larger.

### Configuration and data

- `~/.aigrep/config.toml` keeps the settings (change them in Settings, `s`, which shows the
  matching lines of the file), saved and recent searches, plus two settings you may edit by hand:

    ```toml
    editor = "code"                         # `e` uses this before $VISUAL / $EDITOR
    project_roots = ["~/code", "~/work"]    # where to look for project-local stores (Aider)
    ```

- The index lives in your platform's data directory (`~/.local/share/aigrep` on Linux,
  `~/Library/Application Support/aigrep` on macOS, `%APPDATA%\aigrep` on Windows).
- The Semantic model lives in `semantic/` of that data directory, even when the index is moved to
  the cache directory (`[index] location = "cache"`), so the OS never deletes a large download.
- `AIGREP_HOME=<dir>` moves the config, the index and the Semantic model into `<dir>`.

---

## Use it from your agent

`@aigrep/mcp` is a local MCP server on the same index: your AI coding tool can search your past
sessions, read one, list the sessions that touched a file and see each harness's status, then hand
you the command to resume a session. It is read-only and every secret stays redacted. See
[`crates/aigrep-mcp`](crates/aigrep-mcp/README.md) for its tools and the `recall` prompt.

Add it to your MCP host with one of these:

<details>
<summary><strong>Claude Code</strong></summary>

```sh
claude mcp add aigrep -- npx -y @aigrep/mcp                 # add --scope user for every project
```

</details>

<details>
<summary><strong>Codex</strong></summary>

`codex mcp add aigrep -- npx -y @aigrep/mcp`, or in `~/.codex/config.toml`:

```toml
[mcp_servers.aigrep]
command = "npx"
args = ["-y", "@aigrep/mcp"]
```

</details>

<details>
<summary><strong>Copilot CLI</strong></summary>

`copilot mcp add aigrep -- npx -y @aigrep/mcp`, or in `~/.copilot/mcp-config.json`:

```json
{
    "mcpServers": {
        "aigrep": {
            "type": "local",
            "command": "npx",
            "args": ["-y", "@aigrep/mcp"],
            "tools": ["*"]
        }
    }
}
```

</details>

<details>
<summary><strong>OpenCode</strong></summary>

`opencode mcp add aigrep -- npx -y @aigrep/mcp`, or in `opencode.jsonc`:

```jsonc
{
    "$schema": "https://opencode.ai/config.json",
    "mcp": {
        "servers": {
            "aigrep": {
                "type": "local",
                "command": ["npx", "-y", "@aigrep/mcp"],
            },
        },
    },
}
```

</details>

<details>
<summary><strong>Claude Desktop</strong></summary>

In `claude_desktop_config.json` (macOS `~/Library/Application Support/Claude/`, Windows
`%APPDATA%\Claude\`, Linux `~/.config/Claude/`), then restart Claude Desktop:

```json
{
    "mcpServers": {
        "aigrep": {
            "command": "npx",
            "args": ["-y", "@aigrep/mcp"]
        }
    }
}
```

</details>

<details>
<summary><strong>VS Code</strong></summary>

In `.mcp.json` at the workspace root, or `~/.copilot/mcp-config.json` for every workspace:

```json
{
    "mcpServers": {
        "aigrep": {
            "type": "stdio",
            "command": "npx",
            "args": ["-y", "@aigrep/mcp"]
        }
    }
}
```

</details>

<details>
<summary><strong>Cursor</strong></summary>

In `~/.cursor/mcp.json`, or `.cursor/mcp.json` in the project:

```json
{
    "mcpServers": {
        "aigrep": {
            "command": "npx",
            "args": ["-y", "@aigrep/mcp"]
        }
    }
}
```

</details>

Any other MCP host: a stdio server whose command is `npx` with the arguments `-y @aigrep/mcp`. Hosts
launch it in your repo, so `"."` means the current project.

No Node? Install the server from source with `cargo install aigrep-mcp` and use `aigrep-mcp` as the
command, with no arguments.

Then ask your AI coding tool, for example, "what did we decide about the rate limiter last week?", or use the
`recall` prompt (`/mcp__aigrep__recall` in Claude Code).

---

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the development setup, the
tests, adding a harness, and the commit conventions.

## License

[MIT](LICENSE) © 2026 Tine Kondo

The secret-redaction rules adapt regexes from gitleaks and ripsecrets (both MIT): see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
