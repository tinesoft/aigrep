# 05: Case setting

**What to build:** a case row with three choices: smart (the default; ignore case unless the query has a capital letter), ignore and exact. It is saved as `[search] case` and works the same in literal, regex and fuzzy modes, in the TUI and the headless CLI. The case option travels with the match mode into the core's query input. See the [Settings spec](../spec.md): stories 34, 35 and 65, and "Behaviour behind each setting".

**Blocked by:** 02 (Settings screen with theme and accent).

**Status:** ready-for-agent

- [ ] Smart: `todo` matches "TODO" and "todo", while `TODO` matches only "TODO". Ignore always folds case; exact never does.
- [ ] Each case choice holds in literal, regex and fuzzy modes. Exact mode filters the trigram index's candidates with a case-sensitive check.
- [ ] Hit ranges still line up with the matched text in every mode.
- [ ] Core tests for each case choice in each mode (seam 1). One binary test with `case = "exact"` (seam 3). One Harness test for the row (seam 2).
- [ ] The v1 spec's query decisions mention the case option.
