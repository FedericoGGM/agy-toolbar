<p align="center">
  <img src="assets/banner.jpg" alt="agy-toolbar — Fast Rust Status Bar for Antigravity CLI" width="100%" />
</p>

# agy-toolbar

A fast, zero-lag Rust custom status bar for [Antigravity CLI (`agy`)](https://antigravity.google/docs/cli/statusline).

It reads the JSON session snapshot piped to `stdin` by `agy` and renders a compact, width-aware, ANSI-colored 2-line status bar in a few milliseconds.

## Visual Showcase

| Default (`antigravity` / `minimal` / `line`) | Model-reactive (`chameleon`) |
| :---: | :---: |
| ![Default antigravity theme](samples/antigravity-default.gif) | ![Chameleon model-family accents](samples/chameleon-models.gif) |

| Built-in Themes | Capsules + Smooth Bar + Nerd Icons |
| :---: | :---: |
| ![Themes showcase](samples/themes-showcase.gif) | ![Capsules style with smooth bar and Nerd Font icons](samples/capsules-smooth-nerd.gif) |

| ASCII Minimal | Urgent Blink & Session-Delta Flashes |
| :---: | :---: |
| ![ASCII minimal style](samples/ascii-minimal.gif) | ![Urgent state blink and ephemeral delta flashes](samples/urgent-and-flashes.gif) |

## What It Shows

**Line 1 — Model, Context & Cost**
- **Agent state badge**: `READY`, `WORK`, `TOOL`, `REVIEW`, `ASK` (tool confirmation), `AUTH`, `INIT`, `ERR`
- **Active model**: e.g. `Gemini Neon (Medium)`
- **Context window usage**: color-coded progress bar (`green < 60%`, `yellow 60–80%`, `red ≥ 80%`), percentage, token counts (`149k/1.0M`), and `!` warning above 200k tokens
- **Cost consumed**: session USD total (with `~` when estimated, and `+$0.09 sub` when subagents incur cost)
- **Prompt cache hit rate**: percentage of cached input tokens on the current turn

**Line 2 — Workspace, Modes, Quota & Activity**
- **Workspace & Git branch**: directory basename + current branch read directly from `.git/HEAD` (no `git` subprocess), plus a subtle linked-worktree indicator (`[wt]`, `⇄ wt`, or ` wt`) when inside a `git worktree`
- **Active modes**: `PLAN`, `AUTO`, `ACCEPT`, `SANDBOX`, `VIM:<MODE>`
- **Model quota**: lowest remaining quota bucket window (`weekly` or `5h`), percentage, and reset countdown
- **Session activity**: running/total subagents, background tasks, artifacts, and queued inputs

When `terminal_width` tightens (e.g. split panes), secondary details (`(149k/1.0M)`, `(+$0.09 sub)`, `(6d11h)`, long branch names, and activity words) progressively compact before trailing segments are dropped in priority order so the bar never wraps unexpectedly.

## Customization & Themes

### Built-in Themes

| Theme | Description |
| :--- | :--- |
| `auto` *(default)* | Selects `antigravity` when `COLORTERM` is `truecolor`/`24bit` (or `TERM=*-direct`) and `ansi16` otherwise |
| `antigravity` | Signature truecolor dark palette (emerald, sky, amber, coral, violet) |
| `catppuccin-mocha` | Warm pastel dark theme |
| `catppuccin-latte` | High-contrast light terminal theme |
| `tokyo-night` | Deep indigo night palette |
| `gruvbox` | Retro warm earthy palette |
| `dracula` | Classic vibrant dark palette |
| `nord` | Arctic blue-grey palette |
| `cyberpunk` | High-energy neon mint, cyan, yellow, and magenta |
| `mono` | Clean grayscale palette |
| `ansi16` | Standard 16-color SGR palette (no 24-bit RGB escapes) |
| `chameleon` | Model-reactive palette that shifts accents per active model family |

`chameleon` model-family accents (matched against `model.id` and `model.display_name`, falling back to `antigravity`):
- **Orchestrator** — dual-tone gold + cyan
- **Neon** — electric cyan & neon magenta
- **Carbon** — stealth graphite & warm amber-gold
- **Helium** — crisp sky & solar mint
- **Hydrogen** — ice blue & crisp white
- **Argon** — plasma violet & indigo

> `auto` (or an empty theme name) selects `antigravity` when `COLORTERM` is `truecolor`/`24bit` and `ansi16` otherwise.

### Chrome Styles (`--style`)
- `minimal` *(default)* — Clean inline text with subtle dividers
- `capsules` — High-contrast pill badges for agent state and active modes
- `ascii` — Pure ASCII separators and brackets for maximum terminal compatibility
- `compact` — Single-line layout merging line 1 and line 2

### Segment Alignment (`--layout`)
- `left` *(default)* — Joins all segments inline from the left
- `split` — Anchors primary context on the left (`state` + `model` + `ctx` on line 1; `workspace` + `mode` on line 2) and right-aligns secondary telemetry (`cost` + `cache` on line 1; `quota` + `agents` on line 2) to `terminal_width`, progressively compacting and collapsing inline on narrow terminals

### Progress Bars (`--bar`)
- `line` *(default)* — Clean midline horizontal track (`━`/`─`), no outer brackets
- `blocks` — Solid block cells
- `smooth` — Fine sub-cell Unicode progress fill
- `parallelogram` — Slanted block cells
- `dots` — Compact dot meter

### Icon Sets (`--icons`)
- `none` *(default)* — Text-only labels, no icon glyphs required
- `unicode` — Crisp 1-column monochrome geometric symbols (`●`, `◆`, `◧`, `↯`, `◕`, `◈`, `›`) with no color-emoji overrides or fallback-prone `⎇` keyboard glyphs; drops redundant `ctx`, `cache`, and `quota` word labels.
- `nerd` — Nerd Font glyphs including stateful agent/mode badges (``, ``, ``, ``, ``, ``, ``), folder/branch (``, ``), microchip context (``), bolt cache (``), pie-chart quota (``), and compact activity counters (``, ``, ``), omitting redundant word labels (`ctx`, `cache`, `quota`, `agents`). Requires a Nerd Font configured in your **local terminal emulator** (for example: *JetBrainsMono Nerd Font*, *FiraCode Nerd Font*, or *MesloLGS NF*). If icons appear as `?` or missing-glyph boxes, your terminal font does not include Nerd Font glyphs — switch back with:
  ```bash
  agy-toolbar --set icons=unicode
  ```

### Animations, Spinners & Flashes
- **Animation mode (`--anim`)**: `off` *(default)*, `subtle`, `full` (300 ms tick). To enable session-delta flashes (including compaction), set `subtle` or `full`:
  ```bash
  agy-toolbar --set anim=subtle
  ```
- **Spinner style (`--spinner`)**: `braille` *(default)*, `orbit`, `pulse`, `wave`, `ascii`
- **Urgent blink (`urgent_blink`)**: Enabled by default (`true`); applies SGR blink to urgent attention states
- **Ephemeral session-delta flashes**: Short 2.5 s indicators triggered by session changes between renders (skipped when `anim` is `off`):
  - **Compaction** — shown when total input tokens drop by at least `10,000`
  - **Turn timer** — displays elapsed turn duration on completion
  - **Cost pop** — highlights USD jumps of `≥ $0.01`
  - **Subagent completion** — flags newly completed subagents

## CLI Workflows

```bash
# Apply a curated preset with instant 2-line preview (default, nerd, compact, ascii)
agy-toolbar --preset nerd

# Visual gallery of all themes, styles, bars, and icon sets
agy-toolbar --preview

# Preview specific flag overrides or presets without modifying config.json
agy-toolbar --preview --theme nord --icons nerd --layout split
agy-toolbar --preview --preset compact

# Animate spinners, context progression, urgent blink, and flashes in-place
agy-toolbar --preview --live

# Diagnose terminal truecolor, font glyph cell alignment, config.json, and agy hook
agy-toolbar --doctor

# Validate & switch settings atomically with instant 2-line preview
agy-toolbar --set theme=nord layout=split anim=subtle

# Override or clear ('none') nested semantic hex colors or booleans via --set
agy-toolbar --set urgent_blink=false colors.state_ready=#34d399
agy-toolbar --set colors.state_ready=none

# List built-in theme names or inspect resolved config as JSON
agy-toolbar --list-themes
agy-toolbar --print-config

# Usage and version
agy-toolbar --help
agy-toolbar --version
```

### Configuration Precedence & Environment

Settings resolve in order from highest to lowest priority:

```text
CLI flags > environment variables > config.json > built-in defaults
```

- **CLI flags**: `--theme`, `--style`, `--layout`, `--bar`, `--icons`, `--anim`, `--spinner`, `--config <path>` (both `--flag val` and `--flag=val` forms are supported; unknown flags are ignored so `statusLine` never crashes)
- **Environment variables**: `AGY_TOOLBAR_THEME`, `AGY_TOOLBAR_STYLE`, `AGY_TOOLBAR_LAYOUT`, `AGY_TOOLBAR_BAR`, `AGY_TOOLBAR_ICONS`, `AGY_TOOLBAR_ANIM`, `AGY_TOOLBAR_SPINNER`, `NO_COLOR`
- **`NO_COLOR` & `TERM=dumb`**: A non-empty `NO_COLOR` strips all ANSI escape sequences and disables animations; `TERM=dumb` disables animations cleanly.

### Custom `config.json`

Default path: `$XDG_CONFIG_HOME/agy-toolbar/config.json` (or `~/.config/agy-toolbar/config.json`).

```json
{
  "theme": "tokyo-night",
  "style": "capsules",
  "layout": "split",
  "bar": "smooth",
  "icons": "nerd",
  "anim": "subtle",
  "spinner": "braille",
  "urgent_blink": true,
  "colors": {
    "state_ready": "#34d399",
    "workspace": "#38bdf8",
    "pill_mode_bg": "#334155"
  },
  "line1": ["state", "model", "effort", "ctx", "cost", "cache"],
  "line2": ["workspace", "branch", "git_op", "mode", "quota", "agents", "title"]
}
```

Available segment keys for `line1` and `line2`: `state`, `mode`, `model`, `effort`, `plan_tier`, `workspace`, `branch`, `git_op`, `title`, `ctx`, `cache`, `agents`, `cost`, `quota`.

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
- `--theme <name>` — Initial theme in `config.json` (e.g. `antigravity`, `chameleon`)
- `--style <name>` — Initial style in `config.json` (`minimal`, `capsules`, `ascii`, `compact`)
- `--layout <name>` — Initial segment alignment in `config.json` (`left`, `split`)
- `--bar <name>` — Initial bar style in `config.json` (`line`, `blocks`, `smooth`, `parallelogram`, `dots`)
- `--icons <name>` — Initial icon mode in `config.json` (`none`, `unicode`, `nerd`)
- `--anim <mode>` — Initial animation mode in `config.json` (`off`, `subtle`, `full`)
- `--reset-config` — Overwrite existing `config.json` and reset `statusLine.command` args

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
