Type: grilling
Status: resolved

## Question

All 22 harness store research tickets are resolved. Go through `plan.md`'s adapter table row by row
with the user and accept or reject each change the research proposes. Then port the result back
into `docs/design/plan.md` (adapter table, data-model notes) and `docs/design/Main.dc.html` (the `H`
table, Sources mock store paths, resume commands, reason texts, warnings).

Proposed changes (see each ticket's Answer):
- **Support level:**
  - Zed: partial (was experimental)
  - Vibe: partial (was full)
  - goose: partial (was experimental)
  - Continue: partial (was experimental)
  - Qwen: full (was experimental)
  - Kilo: full (was experimental)
  - Antigravity: partial (was experimental)
  - Windsurf Cascade: experimental (was partial)
  - Cline: full only if resume can vary per session
  - Grok Build: full, provisionally
  - Factory Droid and Amp: stay experimental
- **Resume:**
  - Qwen: `qwen --resume {id}` (was none)
  - goose: `goose session --resume --session-id {id}` (the mock is wrong)
  - Kilo: `kilo -s {id}`
  - Kiro, Antigravity, Cursor, Roo, Cline: their CLI sessions can resume
  - Continue: `cn --fork {id}`, labelled as a fork?
  - Aider: restores the whole file (`{project}`/`{source_path}` placeholders)
  - Reason texts to rewrite: Zed, Continue, Copilot VS Code, Windsurf (retired)
- **Store paths:** nearly every mock path is incomplete or wrong (Antigravity, Qwen, opencode,
  Kilo, Cursor, Amp especially).

Scope calls:
1. **Devin CLI / Devin Local.** Every new Windsurf session goes there. Add a harness (a new code), or
   let `wsf` read both stores?
2. **Encrypted legacy stores** (Antigravity `.pb`, Windsurf Cascade `.pb`). Reading them needs a key
   embedded in the vendor's app. Ship that decryption, or index metadata only with a Sources
   warning?
3. **Naming.** Cursor is now branded as the "Grok Build" desktop app (2026-11-30), which clashes
   with xAI's `grok` CLI (`grk`). Decide the display names and codes.
4. **Amp** keeps no local transcripts since 2026-04. Keep it (leftovers only, with a Sources note),
   drop it, or offer an opt-in `amp threads export` (which breaks local-only)?
5. **Gemini CLI "legacy".** Its free and Pro users moved to the Antigravity CLI. Keep the label?

Also port into `Main.dc.html` from [Exit actions](05-exit-actions.md): a pwsh tab in the shell hook
modal; the new toast after appending the hook (`added to <rc> · path copied · start aig with "aig"
in a new shell`) and the "didn't start through the hook" toast; the faint orphan `[r] resume in ~`
for harnesses that resume only from the project folder; the faint `o` with its reason; and the Quit
modal and summary copy after a hook append.

## Answer

Decided in a grilling session on 2026-12-11. Every recommendation was accepted; the user added the sunset
rule. The result is ported into [`plan.md`](../../../docs/design/plan.md) (the *Adapters* table, which now
holds the store, resume, from-project flag and reason for each harness), [`design.md`](../../../docs/design/design.md)
(chips) and [`Main.dc.html`](../../../docs/design/Main.dc.html) (`H` table, per-session resume, Sources rows).

### Rules

- **Support level measures reading only**, not resume. Full: a documented or open, stable format with
  roles, project and timestamps. Partial: readable, but key fields or some stores are missing, or the
  schema is private and changes often. Experimental: a reverse-engineered or unofficial schema. (Glossary
  updated.)
- **Resume is per session.** A harness can resume some stores and not others (CLI vs IDE). Fixed here as
  the input to [Adapter trait and session model](30-adapter-trait-and-session-model.md), which designs the
  mechanics.
- **A fork is not resume.** Continue has no resume; its reason text points to `cn --fork {id}`.
- **Sunset harnesses are removed entirely** (no adapter, no leftovers, no Sources row): a product with no
  more public releases, or one that no longer keeps sessions on disk. (Glossary: *Sunset harness*.)
- **Encrypted stores are never decrypted** (no vendor keys shipped). Antigravity's legacy `.pb` files are
  only counted, as a Sources warning.

### The table: 22 → 19 harnesses

- **Removed:** Gemini CLI `gem` (moved to Antigravity CLI), Roo Code `roo` (archived upstream 2026-05-15),
  Amp `amp` (no local transcripts since 2026-04).
- **Windsurf → Devin.** `wsf` becomes **`dvn` "Devin"** (Devin Desktop, formerly Windsurf, and Devin CLI,
  both in `sessions.db`), experimental, `devin -r {id}`. The retired Cascade `.pb` store is not read.
- **Support changes:** Zed ◐, Vibe ◐, goose ◐, Continue ◐, Antigravity ◐, Qwen ●, Kilo ●, Cline ◐
  (stores A/B are unversioned), Grok Build ● (provisional), Factory Droid ○.
- **Resume changes:** Qwen `qwen --resume {id}`, goose `goose session --resume --session-id {id}`, Kilo
  `kilo -s {id}`; CLI-store sessions of Antigravity, Cursor, Kiro, Cline and Kilo resume, IDE ones get a
  reason; Aider restores the whole history file (`{source_path}`).
- **Resumes only from the project folder** (faint `[r] resume in ~` on orphans): cla, agy, kir, aid, cln,
  fdr, qwn, kil, gse. Taken from the research's "run from the project dir"; the adapter ticket may refine it.
- **Names:** `cur` stays "Cursor" with a Sources note that it is now the Grok Build desktop app; `grk`
  stays "Grok Build".
- **New Sources rows:** `note` (Cursor rebrand, Devin, Aider's whole-file resume) and Antigravity's
  encrypted-files warning; the mock's "amp schema v3" warning is gone.

### Ported from Exit actions into the prototype

pwsh tab in the hook modal; the `added to <rc> · path copied · start aig with "aig" in a new shell` and
`this aig didn't start through the hook · path copied · run "aig"` toasts (new `hook` tweak: none / rc /
active); the faint orphan `[r] resume in ~` with its reason; the faint `o` with
`needs tmux, zellij, Windows Terminal or WezTerm` (new `pane` tweak); the Quit modal and exit summary after a
hook append.
