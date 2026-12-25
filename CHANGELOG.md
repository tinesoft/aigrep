## 1.1.0 (2026-12-25)

### 🚀 Features

- **core:** look up a session by key, and give Env a current directory ([13923fb](https://github.com/tinesoft/aigrep/commit/13923fb))
- **core:** resolve a date facet value to a time with time_of ([8398628](https://github.com/tinesoft/aigrep/commit/8398628))
- **index:** keep removed sessions, and ask before a rebuild drops them ([#5](https://github.com/tinesoft/aigrep/pull/5))
- **mcp:** serve list_sources from a new aigrep-mcp binary ([bfa64f4](https://github.com/tinesoft/aigrep/commit/bfa64f4))
- **mcp:** refresh the Index by the spec's rules on every call ([7bc7c7f](https://github.com/tinesoft/aigrep/commit/7bc7c7f))
- **mcp:** list the Sessions that touched a file with sessions_for_file ([cbbf95f](https://github.com/tinesoft/aigrep/commit/cbbf95f))
- **mcp:** read a Session's Messages a page at a time with read_session ([d35b488](https://github.com/tinesoft/aigrep/commit/d35b488))
- **mcp:** search the Index with search_sessions ([49518a2](https://github.com/tinesoft/aigrep/commit/49518a2))
- **mcp:** keep a full search_sessions page within the size limits ([7fa3120](https://github.com/tinesoft/aigrep/commit/7fa3120))
- **mcp:** leave the calling Session out of search_sessions and sessions_for_file ([60e2ad8](https://github.com/tinesoft/aigrep/commit/60e2ad8))
- **mcp:** add the recall prompt ([1bfae3f](https://github.com/tinesoft/aigrep/commit/1bfae3f))
- **semantic:** search by meaning with an opt-in Semantic model ([#4](https://github.com/tinesoft/aigrep/pull/4))
- **tui:** show complete npx commands in the headless block ([2025a89](https://github.com/tinesoft/aigrep/commit/2025a89))

### 🩹 Fixes

- **core:** roll back a failed rescan's open batch ([106bce3](https://github.com/tinesoft/aigrep/commit/106bce3))

### ❤️ Thank You

- Tine Kondo @tinesoft

## 1.0.2 (2026-12-17)

### 🩹 Fixes

- **devcontainer:** install JetBrains Mono, and render media only in it ([e1f2ee0](https://github.com/tinesoft/aigrep/commit/e1f2ee0))
- **tui:** stop start-screen shortcuts from eating the first letter of a query ([c7f2ec4](https://github.com/tinesoft/aigrep/commit/c7f2ec4))

### ❤️ Thank You

- Tine Kondo @tinesoft

## 1.0.1 (2026-12-16)

### 🩹 Fixes

- drop the aig alias and run from npm as npx @aigrep/cli ([d20a940](https://github.com/tinesoft/aigrep/commit/d20a940))
- **npm:** publish the shim as @aigrep/cli, and skip versions already on npm ([1ab5121](https://github.com/tinesoft/aigrep/commit/1ab5121))

### ❤️ Thank You

- Tine Kondo @tinesoft

# 1.0.0 (2026-12-15)

### 🚀 Features

- **actions:** copy, export to Markdown and reveal redacted secrets ([46f22eb](https://github.com/tinesoft/aigrep/commit/46f22eb))
- **adapters:** read Codex CLI rollouts, live, archived and zstd-compressed ([628c1a7](https://github.com/tinesoft/aigrep/commit/628c1a7))
- **adapters:** read opencode's database generations and legacy JSON from a snapshot copy ([7973f2b](https://github.com/tinesoft/aigrep/commit/7973f2b))
- **adapters:** read Cline's three stores and Kilo Code's current and legacy stores ([7c980e8](https://github.com/tinesoft/aigrep/commit/7c980e8))
- **adapters:** read Copilot CLI, Grok Build and Qwen Code sessions ([8afaa9f](https://github.com/tinesoft/aigrep/commit/8afaa9f))
- **adapters:** read Zed, goose and Devin sessions ([a9daa03](https://github.com/tinesoft/aigrep/commit/a9daa03))
- **adapters:** add the Copilot VS Code adapter ([a895d99](https://github.com/tinesoft/aigrep/commit/a895d99))
- **adapters:** add the Cursor adapter ([6c50afd](https://github.com/tinesoft/aigrep/commit/6c50afd))
- **adapters:** add the Antigravity and Kiro adapters ([d5e441c](https://github.com/tinesoft/aigrep/commit/d5e441c))
- **cli:** print grouped plain-text hits for aig "<query>" ([f700b62](https://github.com/tinesoft/aigrep/commit/f700b62))
- **cli:** expose the query language, --json, --file and the mcp stub ([26fdf74](https://github.com/tinesoft/aigrep/commit/26fdf74))
- **config:** read each setting on its own ([3737b1e](https://github.com/tinesoft/aigrep/commit/3737b1e))
- **core:** index Claude Code sessions and run literal searches ([2030390](https://github.com/tinesoft/aigrep/commit/2030390))
- **core:** mirror the stores with an incremental, batched index ([04d6dd7](https://github.com/tinesoft/aigrep/commit/04d6dd7))
- **core:** parse the full query language and search in literal, regex and fuzzy modes ([6ff2978](https://github.com/tinesoft/aigrep/commit/6ff2978))
- **core:** redact secrets before indexing ([81f9371](https://github.com/tinesoft/aigrep/commit/81f9371))
- **core:** read Factory Droid sessions (experimental) ([01875ff](https://github.com/tinesoft/aigrep/commit/01875ff))
- **core:** read Continue sessions ([857c299](https://github.com/tinesoft/aigrep/commit/857c299))
- **core:** read Mistral Vibe sessions, both store generations ([51c8b3d](https://github.com/tinesoft/aigrep/commit/51c8b3d))
- **core:** read aider chat histories under the project roots ([b63d69b](https://github.com/tinesoft/aigrep/commit/b63d69b))
- **core:** index stats and a session's messages for the TUI ([4df7974](https://github.com/tinesoft/aigrep/commit/4df7974))
- **core:** expose a session's transcript with truncated messages marked ([2603bb8](https://github.com/tinesoft/aigrep/commit/2603bb8))
- **core:** live indexer with a notify watcher, polling fallback and per-store progress ([3d62d1f](https://github.com/tinesoft/aigrep/commit/3d62d1f))
- **reader:** draw revealed secrets bad and bold, like the prototype ([57390f9](https://github.com/tinesoft/aigrep/commit/57390f9))
- **release:** export the logo sheet to app icons and restore the exe/MSI icon and bundle metadata ([202c31b](https://github.com/tinesoft/aigrep/commit/202c31b))
- **search:** case setting (smart, ignore, exact) in every mode ([b51dacb](https://github.com/tinesoft/aigrep/commit/b51dacb))
- **sources:** add the sources screen and aig sources [--json] ([596e3ae](https://github.com/tinesoft/aigrep/commit/596e3ae))
- **tui:** chrome, Start and Results screens with help and quit modals ([288b83a](https://github.com/tinesoft/aigrep/commit/288b83a))
- **tui:** transcript reader with hit map and hit-to-hit navigation ([e2289f7](https://github.com/tinesoft/aigrep/commit/e2289f7))
- **tui:** cd on exit through the aig() shell hook, and aig init <shell> ([3d16c51](https://github.com/tinesoft/aigrep/commit/3d16c51))
- **tui:** splash, live index meter and results that fill in as the indexer commits ([761ef5a](https://github.com/tinesoft/aigrep/commit/761ef5a))
- **tui:** split layout with facets, hits and a live transcript ([241aa20](https://github.com/tinesoft/aigrep/commit/241aa20))
- **tui:** timeline layout with day rows, session blocks and the selected session's hits ([9eac5b9](https://github.com/tinesoft/aigrep/commit/9eac5b9))
- **tui:** resume, pane, editor and orphan actions ([3fd2926](https://github.com/tinesoft/aigrep/commit/3fd2926))
- **tui:** tree layout with project panel, saved and recent searches ([66aedae](https://github.com/tinesoft/aigrep/commit/66aedae))
- **tui:** show a home glyph before aigrep in the header ([2fa606a](https://github.com/tinesoft/aigrep/commit/2fa606a))
- **tui:** sync the lower band with the design's headless labels ([3413ce7](https://github.com/tinesoft/aigrep/commit/3413ce7))
- **tui:** command palette and mnemonic keys ([6778a19](https://github.com/tinesoft/aigrep/commit/6778a19))
- **tui:** settings screen with theme and accent ([570d0d1](https://github.com/tinesoft/aigrep/commit/570d0d1))
- **tui:** appearance defaults in Settings, applied on launch ([e3fbd58](https://github.com/tinesoft/aigrep/commit/e3fbd58))
- **tui:** privacy settings: redact, allow reveal, remember searches ([0e71ba5](https://github.com/tinesoft/aigrep/commit/0e71ba5))
- **tui:** what enter does (cd on exit, copy path, print path) ([1f505bf](https://github.com/tinesoft/aigrep/commit/1f505bf))
- **tui:** search defaults in Settings: mode, date range, sessions per group ([8bb8e32](https://github.com/tinesoft/aigrep/commit/8bb8e32))
- **tui:** index settings for watch, subagents and index location ([bd991fa](https://github.com/tinesoft/aigrep/commit/bd991fa))
- **tui:** actions settings: editor, new pane, shell hook ([cb910c0](https://github.com/tinesoft/aigrep/commit/cb910c0))

### 🩹 Fixes

- **config:** keep comments and refuse to overwrite an unreadable config.toml ([191b229](https://github.com/tinesoft/aigrep/commit/191b229))
- **config:** putting a table back at its defaults keeps its unknown keys and comments ([33977b4](https://github.com/tinesoft/aigrep/commit/33977b4))
- **export:** never overwrite an existing file ([11a859f](https://github.com/tinesoft/aigrep/commit/11a859f))
- **live:** follow harnesses whose store appears while aig runs ([b1fb174](https://github.com/tinesoft/aigrep/commit/b1fb174))
- **query:** list sessions for term-less queries and load capped sessions' hits on demand ([8fc5eb3](https://github.com/tinesoft/aigrep/commit/8fc5eb3))
- **query:** count the bm25 cutoff after facets ([e1626e0](https://github.com/tinesoft/aigrep/commit/e1626e0))
- **settings:** with reveal off, redaction stays on and the Reader shows no secrets ([24a3f8f](https://github.com/tinesoft/aigrep/commit/24a3f8f))
- **snapshot:** retry when a concurrent drop removes the snapshots dir ([71a7c3f](https://github.com/tinesoft/aigrep/commit/71a7c3f))
- **test:** commit the opencode fixture home hidden by the *.local ignore rule ([4530b65](https://github.com/tinesoft/aigrep/commit/4530b65))
- **tui:** mark partial results as lower bounds in the hit counts ([31172f8](https://github.com/tinesoft/aigrep/commit/31172f8))
- **tui:** say semantic search comes in v1.1 ([0e0f32e](https://github.com/tinesoft/aigrep/commit/0e0f32e))
- **tui:** with remember searches off, don't reuse or list past searches ([3ca690d](https://github.com/tinesoft/aigrep/commit/3ca690d))
- **tui:** only say the index moves when the location differs from the one in use ([d022503](https://github.com/tinesoft/aigrep/commit/d022503))
- **tui:** open the terminal before entering raw mode ([20dc8cc](https://github.com/tinesoft/aigrep/commit/20dc8cc))

### 🔥 Performance

- **query:** keep searches under 50 ms on 5k sessions ([b62363a](https://github.com/tinesoft/aigrep/commit/b62363a))

### ❤️ Thank You

- Tine Kondo @tinesoft