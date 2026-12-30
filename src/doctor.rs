use crate::config::{self, ToolbarConfig};
use crate::preview;
use crate::render;
use crate::state::DeltaFlash;
use crate::theme;
use serde_json::Value;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Result of running `agy-toolbar --doctor`.
#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub output: String,
    pub ok: bool,
}

struct EnvSnapshot {
    colorterm: Option<String>,
    term: Option<String>,
    no_color: bool,
    path_var: Option<std::ffi::OsString>,
    exe_path: Option<PathBuf>,
    settings_path: Option<PathBuf>,
}

/// Inspects terminal color support, `$PATH`, `config.json`, `settings.json` hook, and glyph cell alignment.
pub fn run_doctor(config_path: Option<&Path>, cfg: &ToolbarConfig) -> DoctorReport {
    let settings_path = env::var_os("AGY_SETTINGS_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
                PathBuf::from(home)
                    .join(".gemini")
                    .join("antigravity-cli")
                    .join("settings.json")
            })
        });

    let snap = EnvSnapshot {
        colorterm: env::var("COLORTERM").ok(),
        term: env::var("TERM").ok(),
        no_color: env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        path_var: env::var_os("PATH"),
        exe_path: env::current_exe().ok(),
        settings_path,
    };

    run_doctor_with_snapshot(config_path, cfg, &snap)
}

fn run_doctor_with_snapshot(
    config_path: Option<&Path>,
    cfg: &ToolbarConfig,
    snap: &EnvSnapshot,
) -> DoctorReport {
    let mut lines = Vec::new();
    let mut ok = true;

    lines.push(format!(
        "agy-toolbar {} — doctor",
        env!("CARGO_PKG_VERSION")
    ));
    lines.push(String::new());

    // 1. Terminal & color capability
    let truecolor = theme::supports_truecolor_env(snap.colorterm.as_deref(), snap.term.as_deref());
    let active_palette = theme::resolve(&cfg.theme, "", "", &cfg.colors, truecolor);
    let ct_display = snap.colorterm.as_deref().unwrap_or("<unset>");
    let term_display = snap.term.as_deref().unwrap_or("<unset>");

    if snap.no_color {
        lines.push(format!(
            "[OK]   terminal: TERM={term_display} COLORTERM={ct_display} (NO_COLOR active -> plain text)"
        ));
    } else if truecolor {
        lines.push(format!(
            "[OK]   terminal: truecolor detected (COLORTERM={ct_display}, TERM={term_display}) -> palette '{}'",
            active_palette.name
        ));
    } else if active_palette.is_ansi16 {
        lines.push(format!(
            "[WARN] terminal: 24-bit COLORTERM not set (COLORTERM={ct_display}, TERM={term_display}) -> using 16-color palette '{}'",
            active_palette.name
        ));
    } else {
        lines.push(format!(
            "[WARN] terminal: 24-bit COLORTERM not set (COLORTERM={ct_display}, TERM={term_display}), but theme '{}' forces 24-bit RGB",
            cfg.theme
        ));
    }

    // 2. Executable & PATH check
    if let Some(exe) = &snap.exe_path {
        let in_path = exe
            .parent()
            .is_some_and(|dir| dir_in_path(dir, snap.path_var.as_deref()));
        if in_path {
            lines.push(format!(
                "[OK]   binary:   {} (directory is in PATH)",
                exe.display()
            ));
        } else {
            lines.push(format!(
                "[WARN] binary:   {} (parent directory not in PATH)",
                exe.display()
            ));
        }
    }

    // 3. Toolbar config.json check
    match config_path {
        Some(path) => match config::inspect_config_file(path) {
            Ok(None) => lines.push(format!(
                "[OK]   config:   {} (not created yet; using built-in defaults)",
                path.display()
            )),
            Ok(Some(warnings)) if warnings.is_empty() => {
                lines.push(format!("[OK]   config:   {} (valid)", path.display()))
            }
            Ok(Some(warnings)) => lines.push(format!(
                "[WARN] config:   {} ({})",
                path.display(),
                warnings.join("; ")
            )),
            Err(err) => {
                ok = false;
                lines.push(format!("[ERR]  config:   {err}"));
            }
        },
        None => lines.push("[WARN] config:   could not determine default config path".to_string()),
    }

    // 4. Antigravity settings.json statusLine hook check
    match &snap.settings_path {
        Some(settings) => {
            let (status_ok, msg) = inspect_agy_hook(settings, snap.path_var.as_deref());
            if !status_ok {
                ok = false;
            }
            lines.push(msg);
        }
        None => {
            lines.push("[WARN] agy hook: could not determine HOME for settings.json".to_string())
        }
    }

    // 5. Effective settings + glyph cell alignment ruler + sample render
    lines.push(String::new());
    lines.push(format!(
        "Effective settings: theme={} (resolved={}) style={} layout={} bar={} icons={} anim={} spinner={}",
        cfg.theme, active_palette.name, cfg.style, cfg.layout, cfg.bar, cfg.icons, cfg.anim, cfg.spinner
    ));
    lines.push(String::new());
    lines.push("Glyph alignment ruler (rightmost '|' bars must align vertically):".to_string());
    for row in alignment_ruler_rows() {
        lines.push(row.to_string());
    }
    lines.push(
        "  (If 'nerd' shows '?' boxes or a shifted '|', install a Nerd Font or run: agy-toolbar --set icons=unicode)"
            .to_string(),
    );
    lines.push(String::new());
    lines.push("Live sample:".to_string());
    lines.push(render::render_with_config(
        &preview::sample_showcase_payload(),
        cfg,
        1,
        &DeltaFlash::default(),
    ));

    DoctorReport {
        output: lines.join("\n"),
        ok,
    }
}

fn alignment_ruler_rows() -> [&'static str; 3] {
    [
        "  ascii   | 1  2  3  4  5  6 |",
        "  unicode | ●  ◆  ◧  ↯  ◕  ◈ |",
        "  nerd    | \u{f00c}  \u{f07b}  \u{e725}  \u{f2db}  \u{f0e7}  \u{f200} |",
    ]
}

fn dir_in_path(dir: &Path, path_var: Option<&OsStr>) -> bool {
    let Some(raw) = path_var else {
        return false;
    };
    env::split_paths(raw).any(|p| p == dir)
}

fn command_resolves(cmd: &str, path_var: Option<&OsStr>) -> Result<String, String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return Err("statusLine.command is empty".to_string());
    }
    if Path::new(trimmed).is_file() {
        return Ok(trimmed.to_string());
    }
    let bin = trimmed.split_whitespace().next().unwrap_or("");
    let bin_path = Path::new(bin);
    if bin.contains('/') {
        if bin_path.is_file() {
            Ok(bin.to_string())
        } else {
            Err(format!("statusLine.command binary not found at '{bin}'"))
        }
    } else if let Some(raw_path) = path_var {
        for dir in env::split_paths(raw_path) {
            let candidate = dir.join(bin);
            if candidate.is_file() {
                return Ok(candidate.display().to_string());
            }
        }
        Err(format!("statusLine.command '{bin}' not found in PATH"))
    } else {
        Err(format!(
            "statusLine.command '{bin}' could not be verified (PATH unset)"
        ))
    }
}

fn inspect_agy_hook(settings_path: &Path, path_var: Option<&OsStr>) -> (bool, String) {
    let contents = match fs::read_to_string(settings_path) {
        Ok(c) => c,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return (
                true,
                format!(
                    "[WARN] agy hook: {} not found (run ./install.sh to configure statusLine)",
                    settings_path.display()
                ),
            );
        }
        Err(err) => {
            return (
                false,
                format!(
                    "[ERR]  agy hook: failed to read {}: {err}",
                    settings_path.display()
                ),
            );
        }
    };

    let parsed: Value = match serde_json::from_str(&contents) {
        Ok(v) => v,
        Err(err) => {
            return (
                false,
                format!(
                    "[ERR]  agy hook: malformed JSON in {}: {err}",
                    settings_path.display()
                ),
            );
        }
    };

    let Some(sl) = parsed.get("statusLine").and_then(Value::as_object) else {
        return (
            true,
            format!(
                "[WARN] agy hook: no statusLine configured in {} (run ./install.sh)",
                settings_path.display()
            ),
        );
    };

    if sl.get("enabled").and_then(Value::as_bool) == Some(false) {
        return (
            true,
            format!(
                "[WARN] agy hook: statusLine is disabled in {}",
                settings_path.display()
            ),
        );
    }

    let cmd = sl.get("command").and_then(Value::as_str).unwrap_or("");
    match command_resolves(cmd, path_var) {
        Ok(resolved_bin) => (
            true,
            format!(
                "[OK]   agy hook: {} -> {}",
                settings_path.display(),
                resolved_bin
            ),
        ),
        Err(reason) => (
            false,
            format!("[ERR]  agy hook: {} ({reason})", settings_path.display()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "agy-toolbar-doctor-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn alignment_ruler_rows_have_identical_character_count() {
        let rows = alignment_ruler_rows();
        let expected = rows[0].chars().count();
        for row in rows {
            assert_eq!(row.chars().count(), expected, "misaligned ruler row: {row}");
            assert!(row.ends_with('|'));
        }
    }

    #[test]
    fn doctor_reports_healthy_setup_and_detects_broken_config_or_hook() {
        let dir = temp_dir("checks");
        let fake_bin = dir.join("agy-toolbar");
        fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
        let cfg_path = dir.join("config.json");
        fs::write(&cfg_path, r#"{"theme":"nord","icons":"unicode"}"#).unwrap();
        let settings_path = dir.join("settings.json");
        fs::write(
            &settings_path,
            format!(
                r#"{{"statusLine":{{"type":"command","command":"{} --icons unicode","enabled":true}}}}"#,
                fake_bin.display()
            ),
        )
        .unwrap();

        let snap = EnvSnapshot {
            colorterm: Some("truecolor".into()),
            term: Some("xterm-256color".into()),
            no_color: false,
            path_var: Some(dir.as_os_str().to_os_string()),
            exe_path: Some(fake_bin.clone()),
            settings_path: Some(settings_path.clone()),
        };

        let cfg = config::load_config_file(&cfg_path);
        let healthy = run_doctor_with_snapshot(Some(&cfg_path), &cfg, &snap);
        assert!(healthy.ok, "expected healthy report:\n{}", healthy.output);
        assert!(healthy
            .output
            .contains("[OK]   terminal: truecolor detected"));
        assert!(healthy.output.contains("[OK]   config:"));
        assert!(healthy.output.contains("[OK]   agy hook:"));

        // Broken binary path in settings.json fails doctor check with [ERR].
        fs::write(
            &settings_path,
            r#"{"statusLine":{"command":"/nonexistent/agy-toolbar","enabled":true}}"#,
        )
        .unwrap();
        let broken_hook = run_doctor_with_snapshot(Some(&cfg_path), &cfg, &snap);
        assert!(!broken_hook.ok);
        assert!(broken_hook.output.contains("[ERR]  agy hook:"));

        // Malformed config.json fails doctor check with [ERR].
        fs::write(&cfg_path, "{ broken json").unwrap();
        let broken_cfg = run_doctor_with_snapshot(Some(&cfg_path), &cfg, &snap);
        assert!(!broken_cfg.ok);
        assert!(broken_cfg.output.contains("[ERR]  config:"));

        let _ = fs::remove_dir_all(&dir);
    }
}
