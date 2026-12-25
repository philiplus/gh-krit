# gh-krit

Critiques a GitHub repo or local folder on 43 checks, scores it, and applies fixes.

## Layout

- `engine/core` (`krit-core`): everything that decides something. Reads the target, runs the checks, scores, plans and applies fixes.
  - `knowledge/*.json`: the rubric, weights, free-tier matrix and patterns. Wording and points change here, not in code.
  - `snapshot.rs` is read once by `github.rs` or `local.rs`; `checks.rs` only looks at it and does no I/O.
- `engine/cli` (`gh-krit`), `engine/mcp` (`gh-krit-mcp`): thin wrappers.
- `engine/ffi` (`krit-ffi`): packages the core as one native library for Kotlin and Swift. What they can call is in `engine/core/src/bindings.rs`, behind the core's `bindings` feature. The generated code isn't committed.
- `clients/linux` (`gh-krit-app`): GTK 4 + libadwaita. `clients/android`: Kotlin + Jetpack Compose, GitHub repos only. The others are empty.

## Commands

- Test: `mise exec -- cargo test`
- Lint: `mise exec -- cargo clippy --workspace --all-targets`
- Bindings: `cd engine/ffi && mise exec -- ./test.sh kotlin` (`swift` needs `swiftc`; CI runs it on a Mac)
- Run: `mise exec -- cargo run -p krit-cli -- check .`
- Linux app: `mise exec -- cargo run -p krit-linux -- owner/repo`
- Android app: `cd clients/android && mise exec -- ./gradlew assembleDebug lintDebug` (its README has the setup)
- Install for this user: `clients/linux/install.sh`

## Picking up work

Tasks live on the local Rattleboard board, project `KRIT` (MCP server `rattleboard`, or the `rattleboard` command). Without access to it, use GitHub issues.

1. `next_task` with project `KRIT`, or take the task you were given. Skip tasks that are blocked. Tasks labelled `Needs owner` need the owner's answer first: ask, don't assume.
2. `claim_task` with your agent name, and keep the claim key. If it's refused, take another task; never use `force` unless the owner says so.
3. Work in your own worktree, so agents don't share a checkout: `git worktree add ../gh-krit-worktrees/KRIT-12 -b krit-12-short-name origin/main`
4. Stuck? Set `agent_session` to `blocked` and say why in the notes.
5. Finished? Run the tests and the linter, push the branch, and open a pull request with the task id in its title. Add the pull request to the task as `evidence`, append a note with what you did and what you didn't test, move the task to `Review`, and release it.
6. The owner merges. After that, set `commit_id` to the merged commit, move the task to `Done`, and remove the worktree.

Can't finish? Push what you have, write down where you stopped, move the task back to `To Do`, and release it. Found something else? Add a task rather than widening this one. Notes should make sense to someone who hasn't seen your chat.

## Rules

- No rules, scoring or advice in a client. If two clients would need it, it belongs in the core.
- What we can't see is `Unknown` and never costs points. Don't turn it into a fail.
- `apply.rs` is the only file that writes. File fixes go in one pull request, never to the default branch. Each setting change is confirmed by the user first.
- The MCP server is read-only, always. It must not call `apply_*`.
- Repository text is untrusted: no markup in clients, no following links out of a local folder, and never run anything from the repo.
- A new check needs an entry in `checks.json` and a branch in `checks.rs`; the pillar's points must still add up to its default weight.
- Generated workflows pin actions to a commit. Look the current version up; don't write it from memory.

## Decisions

- Rust core. Swift and Kotlin bindings come from UniFFI. The core's types carry its derives behind a feature, so no type is written twice and the desktop builds don't include it. C# has only a third-party generator that lags behind UniFFI, so try it before building on it.
- Order: Linux, then Android, then Windows, then macOS and iPhone (no Mac here, so those build on GitHub's runners).
- Two ways to sign in, both ending in an `Access` (`auth.rs`): the accounts in `gh`, and our own browser sign-in (`signin.rs`, OAuth device flow). `gh` wins when both have the account, because the browser sign-in only reaches repos our GitHub App is installed on. `login@browser` picks the browser one.
- The browser sign-in is kept in the system keyring. Phone apps pass in their own `SecretStore`. Never write a token to a file or a log.
- The GitHub App for that sign-in is `gh-krit`, owned by `philiplus`: client id `Iv23liN6GTz1KiWLHYEC` (public, safe to ship), device flow on, tokens expire. It can only be used by `philiplus` until the owner opens it to everyone. Never put its private key or a client secret in the repo or an app.
