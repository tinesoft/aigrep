Type: grilling
Status: open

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
