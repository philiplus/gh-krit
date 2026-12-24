#!/usr/bin/env bash
# Builds gh-krit and installs it for the current user.
set -euo pipefail
cd "$(dirname "$0")/../.."
mise exec -- cargo build --release --workspace --locked
install -Dm755 -t "$HOME/.local/bin" target/release/gh-krit target/release/gh-krit-mcp target/release/gh-krit-app
install -Dm644 -t "${XDG_DATA_HOME:-$HOME/.local/share}/applications" clients/linux/io.github.philiplus.GhKrit.desktop
echo "Installed gh-krit, gh-krit-mcp and gh-krit-app in ~/.local/bin"
