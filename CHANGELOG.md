# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-30

### Added
- `line` (`━`/`─`, alias `thin`) midline progress bar style (now the default `--bar`), omitting outer `[...]` brackets outside `ascii` mode.
- `auto` theme detection (now the default `--theme`), selecting `antigravity` on 24-bit truecolor terminals (`COLORTERM=truecolor|24bit` or `TERM=*-direct`) and `ansi16` otherwise.
- Curated presets via `--preset <default|nerd|compact|ascii>` with instant 2-line terminal preview.
- `agy-toolbar --doctor` diagnostic command checking terminal truecolor capability, `$PATH`, `config.json` validity, `~/.gemini/antigravity-cli/settings.json` hook status, and a 3-row 1-cell glyph alignment ruler.
- Flag-aware `--preview` filtering and animated in-place `--preview --live` demo mode.
- Optional `--layout split` (`AGY_TOOLBAR_LAYOUT`, `--set layout=split`, `install.sh --layout`) right-aligning secondary telemetry (`cost` + `cache` on line 1; `quota` + `agents` on line 2) to `terminal_width`.
- Subprocess-free git linked-worktree indicator (`[wt]`, `⇄ wt`, or ` wt`) distinguishing `git worktree` checkouts from primary `.git/` directories and `.git/modules/*` submodules.
- Progressive two-pass width compaction (`Full` → `Compact` → segment drop) that strips secondary parentheticals, truncates long branch names, and shortens activity words before dropping trailing segments on narrow panes.

### Changed
- Redesigned `unicode` and `nerd` icon sets to strictly 1-cell monochrome glyphs (removing 2-cell `⚡` emoji and fallback-prone `⎇`), added stateful agent/mode icons, dropped redundant `ctx`/`cache`/`quota` word labels in icon modes, and applied SGR bold/dim typographic hierarchy.
- Hardened `--set` with strict all-or-nothing key, enum, boolean, and `#RRGGBB` color token validation (plus `colors.<token>=none` to clear overrides) and non-zero exit codes on invalid CLI mutations.
- Upgraded `samples/generate_gifs.py` with fallback font glyph resolution and regenerated all showcase GIFs in `samples/`.

### Fixed
- Preserved SGR urgent blink (`\x1b[5m`) across internal `\x1b[0m` resets in multi-span Powerline capsule pills.
- Removed `branches: [main]` filter on `pull_request` in `.github/workflows/ci.yml` so stacked feature-branch PRs run CI.

## [0.1.1] - 2026-12-29

### Added
- Live terminal X demo video (`samples/agy-toolbar-v0.1.0-x.mp4`) and generator script (`samples/generate_x_video.py`).

### Changed
- Documented icon sets (`none`, `unicode`, `nerd`), Nerd Font requirements and recommended fonts, the `⎇` (`U+2387`) branch glyph behavior, and `anim=subtle` / `anim=full` for compaction/delta flashes in `README.md`.
- Resolved user font directory dynamically via `Path.home()` in `samples/generate_gifs.py`.

## [0.1.0] - 2026-12-28

### Added
- Fast Rust 2-line status bar for Antigravity CLI (`agy`) reading session JSON from `stdin` and emitting width-aware ANSI output.
- Built-in themes: `antigravity`, `catppuccin-mocha`, `catppuccin-latte`, `tokyo-night`, `gruvbox`, `dracula`, `nord`, `cyberpunk`, `mono`, `ansi16`, and model-reactive `chameleon`.
- Chrome styles (`minimal`, `capsules`, `ascii`, `compact`), progress bar styles (`blocks`, `smooth`, `parallelogram`, `dots`), and icon sets (`none`, `unicode`, `nerd`).
- Animation modes (`off`, `subtle`, `full`), spinner styles (`braille`, `orbit`, `pulse`, `wave`, `ascii`), urgent-state blink (`urgent_blink`), and ephemeral session-delta flashes (compaction, turn timer, cost pop, subagent completion).
- Direct `.git/HEAD` branch reader (no `git` subprocess) and quota window label (`weekly` / `5h`).
- CLI configuration workflows (`--preview`, `--list-themes`, `--set`, `--print-config`, `--help`, `--version`), `config.json` loading, environment variable overrides, and `NO_COLOR` / `TERM=dumb` handling.
- `install.sh` one-liner installer/uninstaller and sample GIF gallery (`samples/`).
- CI pipeline with Ruff, `bash -n`, `cargo fmt`, `cargo clippy`, and Gitleaks secret scanning.

[Unreleased]: https://github.com/FedericoGGM/agy-toolbar/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/FedericoGGM/agy-toolbar/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/FedericoGGM/agy-toolbar/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/FedericoGGM/agy-toolbar/releases/tag/v0.1.0
