# gh-krit

gh-krit scores a GitHub repository or local folder on 43 checks, shows what each fix is worth, and applies the ones you choose.

It covers first impressions, docs, releases, CI, security, community, governance and readiness for coding agents. It knows what GitHub Free gives public and private repos, so it won't tell you to turn on something you'd have to pay for.

## Install

You need [mise](https://mise.jdx.dev), and GTK 4 with libadwaita 1.6 or newer for the app.

```sh
clients/linux/install.sh
```

This puts `gh-krit`, `gh-krit-mcp` and `gh-krit-app` in `~/.local/bin`, and adds the app to your launcher.

There's an early Android app too. It isn't released yet, so you [build it yourself](clients/android/README.md).

## Sign in

If you use [GitHub CLI](https://cli.github.com), gh-krit uses the accounts you're signed in to there. Otherwise, sign in with your browser: run `gh-krit login`, or use the account button in the app.

A browser sign-in can score any public repo. To read private repos or apply fixes, [choose which repos gh-krit may reach](https://github.com/apps/gh-krit/installations/new). The sign-in is kept in your system's keyring; `gh-krit logout` removes it.

Local folders need no account.

> [!NOTE]
> Until the first release, only the owner of this repo can use the browser sign-in.

## Usage

```sh
gh-krit check owner/repo          # score and quick wins
gh-krit check . --all             # every check, on a local folder
gh-krit fixes owner/repo          # what can be fixed
gh-krit fixes owner/repo dependabot agents_md    # preview the files
gh-krit apply owner/repo dependabot agents_md    # open one pull request
```

| | GitHub repo | Local folder |
|---|---|---|
| File fixes | One pull request with the fixes you chose | Written to the folder, not committed |
| Settings | Changed one at a time, after you confirm | Not available |
| Checks only GitHub can answer | Checked | Shown as unknown, and not scored |

> [!NOTE]
> gh-krit never pushes to your default branch, and `apply` always asks first.

## For coding agents

`gh-krit-mcp` is a read-only MCP server. Agents can critique a repo and preview fixes; only you can apply them.

```sh
claude mcp add gh-krit -- gh-krit-mcp
```

## How it fits together

```mermaid
flowchart LR
  G[GitHub API] --> C
  L[Local folder] --> C
  C[engine/core<br>reads, checks, scores, fixes] --> CLI[gh-krit]
  C --> MCP[gh-krit-mcp]
  C --> A[Linux app]
  C --> D[Android app]
  C -.-> P[Windows, macOS, iPhone: planned]
```

## Licence

[MIT](LICENSE)
