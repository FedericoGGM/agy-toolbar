use crate::config::ToolbarConfig;
use crate::payload::StatusPayload;
use crate::render::render_with_config;
use crate::state::DeltaFlash;
use crate::theme::THEME_NAMES;
use std::io::{self, Write};
use std::thread;
use std::time::Duration;

const BUILTIN_THEMES: &[&str] = &[
    "antigravity",
    "catppuccin-mocha",
    "catppuccin-latte",
    "tokyo-night",
    "gruvbox",
    "dracula",
    "nord",
    "cyberpunk",
    "mono",
    "ansi16",
];

const CHAMELEON_MODELS: &[(&str, &str)] = &[
    ("gemini-neon", "Gemini Neon (Medium)"),
    ("gemini-carbon", "Gemini Carbon (High)"),
    ("gemini-helium", "Gemini Helium (Low)"),
    ("gemini-hydrogen", "Gemini Hydrogen"),
    ("gemini-argon", "Gemini Argon (Fast)"),
    ("orchestrator-v1", "Orchestrator"),
];

const CHROME_STYLES: &[&str] = &["minimal", "capsules", "ascii", "compact"];
const BAR_STYLES: &[&str] = &["line", "blocks", "smooth", "parallelogram", "dots"];
const ICON_SETS: &[&str] = &["none", "unicode", "nerd"];

/// Lists all built-in theme names, one per line.
pub fn list_themes() -> String {
    THEME_NAMES.join("\n")
}

/// Returns a representative 2-line status payload for CLI previews (`--set`, `--preset`, `--doctor`, TTY sample).
pub fn sample_showcase_payload() -> StatusPayload {
    mock_payload(
        "working",
        "gemini-neon",
        "Gemini Neon (Medium)",
        38.4,
        false,
    )
}

/// Renders the full visual gallery using default settings.
#[allow(dead_code)]
pub fn render_preview() -> String {
    render_preview_with(&ToolbarConfig::default(), false)
}

/// Renders an effective-config showcase and (unless `filtered` by CLI flags) the full gallery of themes, styles, bars, and icons.
pub fn render_preview_with(cfg: &ToolbarConfig, filtered: bool) -> String {
    let mut out = String::new();
    let flash = DeltaFlash::default();
    let tick = 1u64;

    let idle_payload = mock_payload("idle", "gemini-neon", "Gemini Neon (Medium)", 14.2, false);
    let working_payload = mock_payload(
        "working",
        "gemini-argon",
        "Gemini Argon (Fast)",
        63.5,
        false,
    );
    let ask_payload = mock_payload(
        "tool_use",
        "gemini-carbon",
        "Gemini Carbon (High)",
        42.0,
        true,
    );
    let high_ctx_payload = mock_payload(
        "working",
        "gemini-neon",
        "Gemini Neon (Medium)",
        88.4,
        false,
    );

    // Section 0: Effective / requested configuration across states
    out.push_str(&format!(
        "=== Effective Config (theme={}, style={}, layout={}, bar={}, icons={}, anim={}) ===\n",
        cfg.theme, cfg.style, cfg.layout, cfg.bar, cfg.icons, cfg.anim
    ));
    for (label, payload) in [
        ("ready", &idle_payload),
        ("working", &working_payload),
        ("urgent / ask", &ask_payload),
    ] {
        out.push_str(&format!("\n[{label}]\n"));
        out.push_str(&render_with_config(payload, cfg, tick, &flash));
        out.push('\n');
    }

    if filtered {
        return out;
    }

    // Section 1: Built-in themes
    out.push_str("\n=== Themes ===\n");
    for theme in BUILTIN_THEMES {
        let cfg = ToolbarConfig {
            theme: (*theme).to_string(),
            ..ToolbarConfig::default()
        };
        out.push_str(&format!("\n[{theme}]\n"));
        out.push_str(&render_with_config(&idle_payload, &cfg, tick, &flash));
        out.push('\n');
    }

    // Section 2: Chameleon model-reactive palettes
    out.push_str("\n=== Chameleon (Model-Reactive) ===\n");
    for (idx, (model_id, display_name)) in CHAMELEON_MODELS.iter().enumerate() {
        let payload = match idx % 3 {
            0 => mock_payload("idle", model_id, display_name, 22.0, false),
            1 => mock_payload("working", model_id, display_name, 58.0, false),
            _ => mock_payload("tool_use", model_id, display_name, 74.0, false),
        };
        let cfg = ToolbarConfig {
            theme: "chameleon".to_string(),
            ..ToolbarConfig::default()
        };
        out.push_str(&format!("\n[chameleon: {display_name}]\n"));
        out.push_str(&render_with_config(&payload, &cfg, tick, &flash));
        out.push('\n');
    }

    // Section 3: Chrome styles
    out.push_str("\n=== Chrome Styles ===\n");
    for style in CHROME_STYLES {
        let payload = if *style == "compact" {
            &working_payload
        } else {
            &ask_payload
        };
        let cfg = ToolbarConfig {
            style: (*style).to_string(),
            ..ToolbarConfig::default()
        };
        out.push_str(&format!("\n[style: {style}]\n"));
        out.push_str(&render_with_config(payload, &cfg, tick, &flash));
        out.push('\n');
    }
    let split_cfg = ToolbarConfig {
        layout: "split".to_string(),
        icons: "unicode".to_string(),
        ..ToolbarConfig::default()
    };
    out.push_str("\n[layout: split]\n");
    out.push_str(&render_with_config(
        &working_payload,
        &split_cfg,
        tick,
        &flash,
    ));
    out.push('\n');

    // Section 4: Bar styles
    out.push_str("\n=== Bar Styles ===\n");
    for bar in BAR_STYLES {
        let cfg = ToolbarConfig {
            bar: (*bar).to_string(),
            ..ToolbarConfig::default()
        };
        out.push_str(&format!("\n[bar: {bar}]\n"));
        out.push_str(&render_with_config(&high_ctx_payload, &cfg, tick, &flash));
        out.push('\n');
    }

    // Section 5: Icon sets
    out.push_str("\n=== Icon Sets ===\n");
    for icons in ICON_SETS {
        let cfg = ToolbarConfig {
            style: "capsules".to_string(),
            bar: "line".to_string(),
            icons: (*icons).to_string(),
            ..ToolbarConfig::default()
        };
        out.push_str(&format!("\n[icons: {icons}]\n"));
        out.push_str(&render_with_config(&working_payload, &cfg, tick, &flash));
        out.push('\n');
    }

    out
}

/// Runs an animated in-place demo of `cfg` across working, tool-use, urgent ask, and turn-complete states.
/// In non-TTY stdout (pipes/CI), writes a single frame and returns immediately without sleeping.
pub fn run_live_preview(cfg: &ToolbarConfig, is_tty: bool) -> io::Result<()> {
    let mut live_cfg = cfg.clone();
    if live_cfg.anim == "off" {
        live_cfg.anim = "subtle".to_string();
    }

    let mut stdout = io::stdout();
    if !is_tty {
        let frame = render_with_config(
            &sample_showcase_payload(),
            &live_cfg,
            1,
            &DeltaFlash::default(),
        );
        writeln!(stdout, "{frame}")?;
        return stdout.flush();
    }

    let total_ticks = 20u64;
    let done_flash = DeltaFlash {
        compact_delta: None,
        turn_duration_ms: Some(3_200),
        cost_delta: Some(0.04),
        subagent_completed: true,
    };
    let mut prev_lines = 0usize;

    for tick in 0..total_ticks {
        let (payload, flash) = if tick < 8 {
            (
                mock_payload(
                    "working",
                    "gemini-neon",
                    "Gemini Neon (Medium)",
                    42.0 + (tick as f64 * 1.8),
                    false,
                ),
                DeltaFlash::default(),
            )
        } else if tick < 13 {
            (
                mock_payload(
                    "tool_use",
                    "gemini-neon",
                    "Gemini Neon (Medium)",
                    57.0 + ((tick - 8) as f64 * 1.5),
                    false,
                ),
                DeltaFlash::default(),
            )
        } else if tick < 16 {
            (
                mock_payload(
                    "tool_use",
                    "gemini-neon",
                    "Gemini Neon (Medium)",
                    65.0,
                    true,
                ),
                DeltaFlash::default(),
            )
        } else {
            (
                mock_payload("idle", "gemini-neon", "Gemini Neon (Medium)", 66.4, false),
                done_flash.clone(),
            )
        };

        let frame = render_with_config(&payload, &live_cfg, tick, &flash);
        if prev_lines > 0 {
            write!(stdout, "\x1b[{prev_lines}A\r\x1b[J")?;
        }
        writeln!(stdout, "{frame}")?;
        stdout.flush()?;
        prev_lines = frame.lines().count().max(1);

        if tick + 1 < total_ticks {
            thread::sleep(Duration::from_millis(180));
        }
    }

    Ok(())
}

fn mock_payload(
    agent_state: &str,
    model_id: &str,
    display_name: &str,
    used_pct: f64,
    tool_confirmation_pending: bool,
) -> StatusPayload {
    let ctx_size: u64 = 1_048_576;
    let total_tokens = ((used_pct / 100.0) * ctx_size as f64).round() as u64;
    let raw = format!(
        r#"{{
            "agent_state": "{agent_state}",
            "tool_confirmation_pending": {tool_confirmation_pending},
            "terminal_width": 100,
            "model": {{
                "id": "{model_id}",
                "display_name": "{display_name}",
                "effort": "medium"
            }},
            "workspace": {{
                "current_dir": "/workspace/agy-toolbar"
            }},
            "cycle_mode": "plan",
            "context_window": {{
                "total_input_tokens": {total_tokens},
                "total_output_tokens": 0,
                "context_window_size": {ctx_size},
                "used_percentage": {used_pct:.1},
                "current_usage": {{
                    "input_tokens": 3000,
                    "cache_read_input_tokens": 1000
                }}
            }},
            "cost": {{
                "total_usd": 0.42,
                "subagent_usd": 0.09
            }},
            "quota": {{
                "gemini-weekly": {{
                    "remaining_fraction": 0.85,
                    "reset_in_seconds": 560580
                }}
            }},
            "subagents": [
                {{ "name": "worker", "status": "running" }},
                {{ "name": "verifier", "status": "idle" }}
            ],
            "task_count": 1,
            "artifact_count": 2
        }}"#
    );
    serde_json::from_str(&raw).expect("valid mock StatusPayload JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_themes_contains_all_theme_names() {
        let output = list_themes();
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), THEME_NAMES.len());
        for name in THEME_NAMES {
            assert!(lines.contains(name), "missing theme name: {name}");
        }
    }

    #[test]
    fn render_preview_includes_all_sections_and_labels() {
        let gallery = render_preview();
        for theme in BUILTIN_THEMES {
            assert!(
                gallery.contains(&format!("[{theme}]")),
                "missing theme label: {theme}"
            );
        }
        for (_, display_name) in CHAMELEON_MODELS {
            assert!(
                gallery.contains(&format!("[chameleon: {display_name}]")),
                "missing chameleon model label: {display_name}"
            );
        }
        for style in CHROME_STYLES {
            assert!(
                gallery.contains(&format!("[style: {style}]")),
                "missing chrome style label: {style}"
            );
        }
        for bar in BAR_STYLES {
            assert!(
                gallery.contains(&format!("[bar: {bar}]")),
                "missing bar style label: {bar}"
            );
        }
        assert!(gallery.contains("[bar: line]"), "missing [bar: line] label");
        for icons in ICON_SETS {
            assert!(
                gallery.contains(&format!("[icons: {icons}]")),
                "missing icon set label: {icons}"
            );
        }
        assert!(gallery.contains("[icons: none]"));
        assert!(gallery.contains("[icons: unicode]"));
        assert!(gallery.contains("[icons: nerd]"));
    }

    #[test]
    fn filtered_preview_shows_only_requested_effective_config() {
        let cfg = ToolbarConfig {
            theme: "nord".to_string(),
            style: "capsules".to_string(),
            bar: "smooth".to_string(),
            icons: "nerd".to_string(),
            ..ToolbarConfig::default()
        };
        let focused = render_preview_with(&cfg, true);
        assert!(focused.contains(
            "=== Effective Config (theme=nord, style=capsules, layout=left, bar=smooth, icons=nerd, anim=off) ==="
        ));
        assert!(focused.contains("[ready]"));
        assert!(focused.contains("[working]"));
        assert!(focused.contains("[urgent / ask]"));
        assert!(!focused.contains("=== Themes ==="));
        assert!(!focused.contains("=== Bar Styles ==="));
    }
}
