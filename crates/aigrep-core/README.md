# aigrep-core

Core library for [aigrep](https://github.com/tinesoft/aigrep): the session model, harness adapters,
the index, the query engine and secret redaction. It has no UI.

It reads the session stores of 19 AI coding harnesses (read-only), redacts secrets, and keeps one
local SQLite index searchable with free text, facets and three match modes. The `aigrep` crate
builds the CLI and the TUI on top of it.
