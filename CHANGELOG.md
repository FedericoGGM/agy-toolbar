# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/FedericoGGM/agy-toolbar/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/FedericoGGM/agy-toolbar/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/FedericoGGM/agy-toolbar/releases/tag/v0.1.0
