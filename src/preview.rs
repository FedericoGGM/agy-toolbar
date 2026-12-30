use crate::config::ToolbarConfig;
use crate::payload::StatusPayload;
use crate::render::render_with_config;
use crate::state::DeltaFlash;
use crate::theme::THEME_NAMES;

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

/// Renders a labeled visual gallery of themes, chameleon model families, chrome styles, and bar styles.
pub fn render_preview() -> String {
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

    // Section 1: Built-in themes
    out.push_str("=== Themes ===\n");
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
}
