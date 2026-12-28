use crate::git;
use crate::payload::{ContextWindow, CostInfo, QuotaBucket, StatusPayload};
use std::collections::BTreeMap;
use std::path::Path;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const BRIGHT_YELLOW: &str = "\x1b[93m";
const GRAY: &str = "\x1b[90m";

const DEFAULT_WIDTH: usize = 120;
const SEP: &str = "\x1b[90m │ \x1b[0m";

/// Renders the two-line (or single-line fallback) ANSI status bar for `agy`.
pub fn render(payload: &StatusPayload) -> String {
    let max_width = payload
        .terminal_width
        .filter(|&w| w > 0)
        .unwrap_or(DEFAULT_WIDTH);

    let line1 = join_fitting(&build_line1(payload), max_width);
    let line2_segments = build_line2(payload);

    if line2_segments.is_empty() {
        line1
    } else {
        let line2 = join_fitting(&line2_segments, max_width);
        if line2.is_empty() {
            line1
        } else {
            format!("{line1}\n{line2}")
        }
    }
}

fn build_line1(p: &StatusPayload) -> Vec<String> {
    let mut segs = Vec::new();

    // 1. Agent state badge
    segs.push(format_state(p));

    // 2. Model name
    if let Some(model) = &p.model {
        let name = model
            .display_name
            .as_deref()
            .or(model.id.as_deref())
            .unwrap_or("unknown");
        segs.push(format!("{BOLD}{name}{RESET}"));
    }

    // 3. Context window usage bar + tokens
    if let Some(ctx) = &p.context_window {
        if let Some(seg) = format_context(ctx, p.exceeds_200k_tokens.unwrap_or(false)) {
            segs.push(seg);
        }
    }

    // 4. Cost consumed
    if let Some(cost) = &p.cost {
        if let Some(seg) = format_cost(cost) {
            segs.push(seg);
        }
    }

    // 5. Prompt cache hit rate (lowest priority on line 1)
    if let Some(ctx) = &p.context_window {
        if let Some(seg) = format_cache_hit(ctx) {
            segs.push(seg);
        }
    }

    segs
}

fn build_line2(p: &StatusPayload) -> Vec<String> {
    let mut segs = Vec::new();

    // 1. Workspace directory + git branch
    let dir_str = p
        .workspace
        .as_ref()
        .and_then(|w| w.current_dir.as_deref().or(w.project_dir.as_deref()))
        .or(p.cwd.as_deref());

    if let Some(dir) = dir_str {
        let path = Path::new(dir);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(dir);

        let branch = git::current_branch(path);
        match branch {
            Some(b) => segs.push(format!("{CYAN}{name}{RESET} {GREEN}({b}){RESET}")),
            None => segs.push(format!("{CYAN}{name}{RESET}")),
        }
    }

    // 2. Active mode pills (cycle_mode, sandbox, vim)
    let mut pills = Vec::new();
    if let Some(mode) = p.cycle_mode.as_deref() {
        let pill = match mode {
            "plan" => format!("{BLUE}{BOLD}PLAN{RESET}"),
            "auto" => format!("{YELLOW}{BOLD}AUTO{RESET}"),
            "accept-edits" => format!("{MAGENTA}{BOLD}ACCEPT{RESET}"),
            other => format!("{DIM}{}{RESET}", other.to_uppercase()),
        };
        pills.push(pill);
    }
    if p.sandbox.as_ref().and_then(|s| s.enabled).unwrap_or(false) {
        pills.push(format!("{GREEN}SANDBOX{RESET}"));
    }
    if let Some(vim_mode) = p.vim.as_ref().and_then(|v| v.mode.as_deref()) {
        pills.push(format!("{CYAN}VIM:{vim_mode}{RESET}"));
    }
    if !pills.is_empty() {
        segs.push(pills.join(" "));
    }

    // 3. Lowest remaining quota bucket
    if let Some(quotas) = &p.quota {
        if let Some(seg) = format_quota(quotas) {
            segs.push(seg);
        }
    }

    // 4. Activity counters (subagents, tasks, artifacts, queued inputs)
    let mut activity = Vec::new();
    if let Some(subagents) = &p.subagents {
        if !subagents.is_empty() {
            let running = subagents
                .iter()
                .filter(|s| s.status.as_deref() == Some("running"))
                .count();
            if running > 0 {
                activity.push(format!("{CYAN}{running}/{} agents{RESET}", subagents.len()));
            } else {
                activity.push(format!("{DIM}{} agents{RESET}", subagents.len()));
            }
        }
    }
    if let Some(tasks) = p.task_count.filter(|&n| n > 0) {
        let label = if tasks == 1 { "task" } else { "tasks" };
        activity.push(format!("{YELLOW}{tasks} {label}{RESET}"));
    }
    if let Some(artifacts) = p.artifact_count.filter(|&n| n > 0) {
        let label = if artifacts == 1 {
            "artifact"
        } else {
            "artifacts"
        };
        activity.push(format!("{DIM}{artifacts} {label}{RESET}"));
    }
    if let Some(queued) = p.pending_input_count.filter(|&n| n > 0) {
        activity.push(format!("{BRIGHT_YELLOW}{queued} queued{RESET}"));
    }
    if !activity.is_empty() {
        segs.push(activity.join(&format!("{GRAY} · {RESET}")));
    }

    segs
}

fn format_state(p: &StatusPayload) -> String {
    if p.tool_confirmation_pending.unwrap_or(false) {
        return format!("{BRIGHT_YELLOW}{BOLD}ASK{RESET}");
    }
    match p.agent_state.as_deref() {
        Some("idle") => format!("{GREEN}{BOLD}READY{RESET}"),
        Some("working") => format!("{CYAN}{BOLD}WORK{RESET}"),
        Some("tool_use") => format!("{YELLOW}{BOLD}TOOL{RESET}"),
        Some("reviewing") => format!("{MAGENTA}{BOLD}REVIEW{RESET}"),
        Some("authenticating") => format!("{BLUE}{BOLD}AUTH{RESET}"),
        Some("initializing") => format!("{DIM}INIT{RESET}"),
        Some("error") => format!("{RED}{BOLD}ERR{RESET}"),
        Some(other) => format!("{DIM}{}{RESET}", other.to_uppercase()),
        None => format!("{DIM}AGY{RESET}"),
    }
}

fn format_context(ctx: &ContextWindow, exceeds_200k: bool) -> Option<String> {
    let pct = ctx.used_percentage.or_else(|| {
        let size = ctx.context_window_size.filter(|&s| s > 0)?;
        let used = ctx.total_input_tokens.unwrap_or(0) + ctx.total_output_tokens.unwrap_or(0);
        Some((used as f64 / size as f64) * 100.0)
    })?;

    let clamped = pct.clamp(0.0, 100.0);
    let color = if clamped >= 80.0 {
        RED
    } else if clamped >= 60.0 {
        YELLOW
    } else {
        GREEN
    };

    let bar = render_bar(clamped, 8);
    let warn = if exceeds_200k {
        format!("{RED}!{RESET}")
    } else {
        String::new()
    };

    let used_tokens = ctx.total_input_tokens.unwrap_or(0) + ctx.total_output_tokens.unwrap_or(0);
    let token_detail = match (used_tokens > 0, ctx.context_window_size.filter(|&s| s > 0)) {
        (true, Some(size)) => format!(
            " {DIM}({}/{}){RESET}",
            format_tokens(used_tokens),
            format_tokens(size)
        ),
        (true, None) => format!(" {DIM}({}){RESET}", format_tokens(used_tokens)),
        _ => String::new(),
    };

    Some(format!(
        "{DIM}ctx{RESET} {color}[{bar}] {clamped:.1}%{RESET}{warn}{token_detail}"
    ))
}

fn format_cache_hit(ctx: &ContextWindow) -> Option<String> {
    let cur = ctx.current_usage.as_ref()?;
    let read = cur.cache_read_input_tokens.unwrap_or(0);
    if read == 0 {
        return None;
    }
    let input = cur.input_tokens.unwrap_or(0);
    let denom = input + read;
    if denom == 0 {
        return None;
    }
    let pct = (read as f64 / denom as f64) * 100.0;
    Some(format!("{DIM}cache {CYAN}{pct:.0}%{RESET}"))
}

fn format_cost(cost: &CostInfo) -> Option<String> {
    let total = cost.total_usd?;
    let prefix = if cost.estimated.unwrap_or(false) {
        "~"
    } else {
        ""
    };

    let formatted = format_usd(total);
    let sub = cost
        .subagent_usd
        .filter(|&s| s >= 0.005)
        .map(|s| format!(" {DIM}(+{} sub){RESET}", format_usd(s)))
        .unwrap_or_default();

    Some(format!("{YELLOW}{prefix}{formatted}{RESET}{sub}"))
}

fn format_quota(quotas: &BTreeMap<String, QuotaBucket>) -> Option<String> {
    let best = quotas
        .values()
        .filter(|q| !q.disabled.unwrap_or(false))
        .filter_map(|q| q.remaining_fraction.map(|f| (f, q)))
        .min_by(|a, b| a.0.total_cmp(&b.0));

    let (frac, bucket) = best?;
    let pct = (frac * 100.0).clamp(0.0, 100.0);
    let color = if pct < 20.0 {
        RED
    } else if pct < 50.0 {
        YELLOW
    } else {
        GREEN
    };

    let reset = bucket
        .reset_in_seconds
        .filter(|&s| s > 0)
        .map(|s| format!(" {DIM}({}){RESET}", format_duration(s)))
        .unwrap_or_default();

    Some(format!("{DIM}quota{RESET} {color}{pct:.0}%{RESET}{reset}"))
}

fn render_bar(pct: f64, width: usize) -> String {
    let filled = ((pct / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    let empty = width - filled;
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

pub fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{}k", (n as f64 / 1_000.0).round() as u64)
    } else {
        n.to_string()
    }
}

pub fn format_usd(amount: f64) -> String {
    if amount > 0.0 && amount < 0.01 {
        format!("${amount:.4}")
    } else {
        format!("${amount:.2}")
    }
}

pub fn format_duration(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;

    if days > 0 {
        format!("{days}d{hours}h")
    } else if hours > 0 {
        format!("{hours}h{mins}m")
    } else if mins > 0 {
        format!("{mins}m")
    } else {
        format!("{secs}s")
    }
}

/// Joins segments in priority order, dropping trailing segments that would exceed `max_width`.
fn join_fitting(segments: &[String], max_width: usize) -> String {
    let sep_width = visible_width(SEP);
    let mut out = String::new();
    let mut current_width = 0usize;

    for (idx, seg) in segments.iter().enumerate() {
        let seg_width = visible_width(seg);
        let needed = if idx == 0 {
            seg_width
        } else {
            sep_width + seg_width
        };

        if idx > 0 && current_width + needed > max_width {
            continue;
        }

        if idx > 0 {
            out.push_str(SEP);
        }
        out.push_str(seg);
        current_width += needed;
    }

    out
}

/// Computes visible terminal column width by ignoring ANSI CSI escape sequences.
pub fn visible_width(s: &str) -> usize {
    let mut width = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            width += 1;
        }
    }
    width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_empty_payload_gracefully() {
        let payload = StatusPayload::default();
        let output = render(&payload);
        assert!(output.contains("AGY"));
    }

    #[test]
    fn renders_full_sample_payload() {
        let raw = include_str!("../testdata/sample.json");
        let payload: StatusPayload = serde_json::from_str(raw).expect("valid sample json");
        let output = render(&payload);
        let lines: Vec<&str> = output.lines().collect();

        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("READY"));
        assert!(lines[0].contains("Gemini Neon (Medium)"));
        assert!(lines[0].contains("14.2%"));
        assert!(lines[0].contains("$0.42"));
        assert!(lines[0].contains("+$0.09 sub"));
        assert!(lines[0].contains("cache"));

        assert!(lines[1].contains("agy-toolbar"));
        assert!(lines[1].contains("PLAN"));
        assert!(lines[1].contains("quota"));
        assert!(lines[1].contains("94%"));
        assert!(lines[1].contains("1/2 agents"));
        assert!(lines[1].contains("1 task"));
        assert!(lines[1].contains("2 artifacts"));
    }

    #[test]
    fn respects_narrow_terminal_width() {
        let raw = include_str!("../testdata/sample.json");
        let mut payload: StatusPayload = serde_json::from_str(raw).expect("valid sample json");
        payload.terminal_width = Some(60);

        let output = render(&payload);
        for line in output.lines() {
            assert!(
                visible_width(line) <= 60,
                "line exceeded width 60 ({}): {line}",
                visible_width(line)
            );
        }
    }

    #[test]
    fn formats_tokens_cost_and_duration() {
        assert_eq!(format_tokens(512), "512");
        assert_eq!(format_tokens(149_318), "149k");
        assert_eq!(format_tokens(1_048_576), "1.0M");

        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.0042), "$0.0042");
        assert_eq!(format_usd(0.4213), "$0.42");

        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(900), "15m");
        assert_eq!(format_duration(11_520), "3h12m");
        assert_eq!(format_duration(560_580), "6d11h");
    }
}
