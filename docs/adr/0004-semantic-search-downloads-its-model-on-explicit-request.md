# Semantic search downloads its model on explicit request

Semantic search ranks Messages by embedding similarity, so it needs a local Semantic model: an
English-only one by default (snowflake-arctic-embed-xs, about 46 MB, roughly 13× the whole aigrep
release), or a multilingual one (multilingual-e5-small, about 250 MB) chosen with `--semantic-model
multilingual`. Neither is shipped with aigrep. When the user runs `aigrep index --semantic` and
confirms, aigrep downloads it once from the project's GitHub releases and checks its checksum.
`--semantic-model <path>` uses a file the user fetched themselves, without touching the network.
This is the only exception to "aigrep never uses the network" (spec US69), which now reads: aigrep
never uses the network, except when you run `aigrep index --semantic` and confirm the model
download.

## Considered options

- **Bundle the model in every release.** Rejected: every user's download grows about 13× (or 70× for the multilingual model), including
  the users who never turn semantic search on.
- **A separate `@aigrep/semantic` npm package.** Rejected, although it kept US69 absolute: it only
  reaches global npm installs. `npx @aigrep/cli` doesn't see it (users would have to type
  `npx -p @aigrep/cli -p @aigrep/semantic aigrep`, and the MCP config the same), and `install.sh`,
  the MSI and `cargo install` users have no npm route at all.
- **A local model server the user already runs (Ollama).** Not chosen as the default, because most
  users don't run one. It can be added later as a second backend.

## Consequences

- The model lives in aigrep's data dir, even when `[index] location = "cache"`, so the OS doesn't
  delete a large download without warning. It doesn't live next to the binary, so it survives npx
  cache clears and aigrep upgrades.
- English is the default because most sessions are written in English and the multilingual model is
  about 5× larger and slower to process past messages; the confirmation prompt shows both sizes.
- Switching Semantic model deletes the old one and recomputes every vector: vectors from two models
  can't be compared. Users pick a model, not languages: a multilingual model can't be cut down.
- A new model version is never fetched silently: aigrep says so and asks for confirmation again.
- `aigrep-mcp` never downloads the model. Without it, a semantic search tells the agent to ask the
  user to run `aigrep index --semantic`.
