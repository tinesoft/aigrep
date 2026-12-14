# 07: Privacy settings: redact, reveal, history

**What to build:** the Privacy section, saved under `[privacy]`.
- **Redact secrets in previews** shows in the warning colour when off. Turning it off asks for confirmation with the same modal `R` uses. While it's off, the Reader shows secrets unredacted and the status bar shows `redaction off` on every screen. Result previews stay redacted, because the index never stores secrets.
- **Allow R to reveal**, when off, makes `R` show a toast saying reveal is off in Settings, and reveal nothing.
- **Remember searches**, when off, stops recording recent searches and hides the Start screen's recent list. Saved searches are kept.

See the [Settings spec](../spec.md), stories 47–52.

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] The rows write `redact`, `allow_reveal` and `history`.
- [ ] Turning redaction off asks first; cancelling leaves it on. With redaction off, the Reader shows the original value and the status bar flag shows on every screen, including after a restart.
- [ ] With reveal off, `R` reveals nothing and shows the toast.
- [ ] With history off, running searches adds nothing to `recent`, and Start shows no recent list. `ctrl-s` and saved searches still work.
- [ ] Harness tests and a snapshot of the warning-coloured row (seam 2). The v1 spec's story 91 lists the new keys.
