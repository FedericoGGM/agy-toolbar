<p align="center">
  <img src="assets/banner.jpg" alt="agy-toolbar — Fast Rust Status Bar for Antigravity CLI" width="100%" />
</p>

# agy-toolbar

A fast, zero-lag Rust custom status bar for [Antigravity CLI (`agy`)](https://antigravity.google/docs/cli/statusline).

It reads the JSON session snapshot piped to `stdin` by `agy` and renders a compact, width-aware, ANSI-colored 2-line status bar in a few milliseconds.

## What It Shows

**Line 1 — Model, Context & Cost**
- **Agent state badge**: `READY`, `WORK`, `TOOL`, `REVIEW`, `ASK` (tool confirmation), `AUTH`, `INIT`, `ERR`
- **Active model**: e.g. `Gemini Neon (Medium)`
- **Context window usage**: color-coded progress bar (`green < 60%`, `yellow 60–80%`, `red ≥ 80%`), percentage, token counts (`149k/1.0M`), and `!` warning above 200k tokens
- **Cost consumed**: session USD total (with `~` when estimated, and `+$0.09 sub` when subagents incur cost)
- **Prompt cache hit rate**: percentage of cached input tokens on the current turn

**Line 2 — Workspace, Modes, Quota & Activity**
- **Workspace & Git branch**: directory basename + current branch read directly from `.git/HEAD` (no `git` subprocess)
- **Active modes**: `PLAN`, `AUTO`, `ACCEPT`, `SANDBOX`, `VIM:<MODE>`
- **Model quota**: lowest remaining quota bucket window (`weekly` or `5h`), percentage, and reset countdown
- **Session activity**: running/total subagents, background tasks, artifacts, and queued inputs

Segments are joined in priority order and automatically dropped when `terminal_width` is narrow so the bar never wraps unexpectedly.

## Quick Install

Requires [Rust/Cargo](https://rustup.rs/).

### One-liner (recommended)

```bash
curl -fsSL https://raw.githubusercontent.com/FedericoGGM/agy-toolbar/main/install.sh | bash
```

### From a local clone

```bash
git clone https://github.com/FedericoGGM/agy-toolbar.git
cd agy-toolbar
./install.sh
```

`install.sh` builds the release binary, installs it to `~/.local/bin/agy-toolbar`, and configures `statusLine` in `~/.gemini/antigravity-cli/settings.json` while preserving all existing settings.

**Install options:**
- `--install-dir <dir>` — Custom install directory (default: `~/.local/bin`)
- `--stack` — Set `"stack_with_default": true` to keep the built-in status line above `agy-toolbar`
- `--no-config` — Install the binary only without editing `settings.json`

## Uninstall

### One-liner

```bash
curl -fsSL https://raw.githubusercontent.com/FedericoGGM/agy-toolbar/main/install.sh | bash -s -- --uninstall
```

### From a local clone

```bash
./install.sh --uninstall
```

`--uninstall` removes `~/.local/bin/agy-toolbar` and deletes the `statusLine` entry from `~/.gemini/antigravity-cli/settings.json` (only if it points to `agy-toolbar`), restoring the built-in status line.

**Uninstall options:**
- `--install-dir <dir>` — Custom install directory where the binary was installed
- `--keep-config` — Remove the binary only; leave `settings.json` untouched
- `--force-config` — Remove `statusLine` even if it points to a different command

## Manual Build & Configuration

```bash
cargo build --release
```

Then enable it inside an `agy` session:

```text
/statusline /path/to/agy-toolbar/target/release/agy-toolbar
```

Or add it to `~/.gemini/antigravity-cli/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "/home/user/.local/bin/agy-toolbar",
    "padding": 0,
    "enabled": true,
    "stack_with_default": false
  }
}
```

## Local Testing

```bash
cargo test
./target/release/agy-toolbar < testdata/sample.json
```
