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
- **Model quota**: lowest remaining quota bucket percentage and reset countdown
- **Session activity**: running/total subagents, background tasks, artifacts, and queued inputs

Segments are joined in priority order and automatically dropped when `terminal_width` is narrow so the bar never wraps unexpectedly.

## Build & Install

```bash
cargo build --release
```

Optionally install into `~/.cargo/bin`:

```bash
cargo install --path .
```

## Configure in `agy`

Point `agy` to the compiled binary inside an active session:

```text
/statusline /home/developer/agy-toolbar/target/release/agy-toolbar
```

Or add it to `~/.gemini/antigravity-cli/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "/home/developer/agy-toolbar/target/release/agy-toolbar",
    "padding": 0,
    "enabled": true,
    "stack_with_default": false
  }
}
```

Set `"stack_with_default": true` to keep the built-in status line above `agy-toolbar`.

## Local Testing

```bash
cargo test
./target/release/agy-toolbar < testdata/sample.json
```
