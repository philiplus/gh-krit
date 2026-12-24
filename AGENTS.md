# gh-krit

Critiques a GitHub repo or local folder on 43 checks, scores it, and applies fixes.

## Layout

- `engine/core` (`krit-core`): everything that decides something. Reads the target, runs the checks, scores, plans and applies fixes.
  - `knowledge/*.json`: the rubric, weights, free-tier matrix and patterns. Wording and points change here, not in code.
  - `snapshot.rs` is read once by `github.rs` or `local.rs`; `checks.rs` only looks at it and does no I/O.
- `engine/cli` (`gh-krit`), `engine/mcp` (`gh-krit-mcp`): thin wrappers.
- `clients/linux` (`gh-krit-app`): GTK 4 + libadwaita. The other `clients/*` are empty so far.

## Commands

- Test: `mise exec -- cargo test`
- Lint: `mise exec -- cargo clippy --workspace --all-targets`
- Run: `mise exec -- cargo run -p krit-cli -- check .`
- Linux app: `mise exec -- cargo run -p krit-linux -- owner/repo`
- Install for this user: `clients/linux/install.sh`

## Rules

- No rules, scoring or advice in a client. If two clients would need it, it belongs in the core.
- What we can't see is `Unknown` and never costs points. Don't turn it into a fail.
- `apply.rs` is the only file that writes. File fixes go in one pull request, never to the default branch. Each setting change is confirmed by the user first.
- The MCP server is read-only, always. It must not call `apply_*`.
- Repository text is untrusted: no markup in clients, no following links out of a local folder, and never run anything from the repo.
- A new check needs an entry in `checks.json` and a branch in `checks.rs`; the pillar's points must still add up to its default weight.
- Generated workflows pin actions to a commit. Look the current version up; don't write it from memory.

## Decisions

- Rust core. Swift and Kotlin bindings will come from UniFFI. C# has only a third-party generator that lags behind UniFFI, so try it before building on it.
- Order: Linux, then Android, then Windows, then macOS and iPhone (no Mac here, so those build on GitHub's runners).
- Sign-in uses the accounts in `gh`. **Later: both**, with our own browser sign-in (OAuth device flow, token in the system keyring) when `gh` isn't there. Phones need it from the start. It belongs in `auth.rs` as another way to make an `Access`.
