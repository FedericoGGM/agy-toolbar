use crate::git;
use crate::payload::{ContextWindow, CostInfo, QuotaBucket, StatusPayload};
use std::collections::BTreeMap;
use std::env;
use std::path::Path;

// 24-bit truecolor palette tuned to match the agy-toolbar banner.
const RESET: &str = "\x1b[0m";
const TEXT_PRIMARY: &str = "\x1b[38;2;226;232;240m"; // #e2e8f0 crisp off-white
const TEXT_SECONDARY: &str = "\x1b[38;2;203;213;225m"; // #cbd5e1 soft silver
const MUTED: &str = "\x1b[38;2;139;149;165m"; // #8b95a5 muted cool slate
const DOT_COLOR: &str = "\x1b[38;2;100;116;139m"; // #64748b subtle middle dot
const SEP_COLOR: &str = "\x1b[38;2;71;85;105m"; // #475569 subtle divider

const EMERALD: &str = "\x1b[38;2;52;211;153m"; // #34d399 healthy / READY / branch / quota
const SKY: &str = "\x1b[38;2;56;189;248m"; // #38bdf8 workspace / cache / WORK
const BLUE: &str = "\x1b[38;2;96;165;250m"; // #60a5fa PLAN / AUTH
const AMBER: &str = "\x1b[38;2;245;158;11m"; // #f59e0b cost
const YELLOW: &str = "\x1b[38;2;251;191;36m"; // #fbbf24 warn / AUTO / TOOL / queued
const BRIGHT_YELLOW: &str = "\x1b[38;2;252;211;77m"; // #fcd34d ASK confirmation
const CORAL: &str = "\x1b[38;2;248;113;113m"; // #f87171 danger / ERR / >200k
const VIOLET: &str = "\x1b[38;2;192;132;252m"; // #c084fc REVIEW / ACCEPT

// Recessed dark-tinted empty bar slots so 0% / unfilled segments never glow.
const BAR_EMPTY_EMERALD: &str = "\x1b[38;2;36;66;59m"; // #24423b
const BAR_EMPTY_YELLOW: &str = "\x1b[38;2;72;58;30m"; // #483a1e
const BAR_EMPTY_CORAL: &str = "\x1b[38;2;74;38;44m"; // #4a262c

const BAR_SEGMENT: &str = "▉"; // 7/8 left block creates crisp 1/8 hairline gaps between cells

const DEFAULT_WIDTH: usize = 120;

/// Renders the two-line (or single-line fallback) ANSI status bar for `agy`.
pub fn render(payload: &StatusPayload) -> String {
    let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    render_with_color(payload, !no_color)
}

pub fn render_with_color(payload: &StatusPayload, use_color: bool) -> String {
    let max_width = payload
        .terminal_width
        .filter(|&w| w > 0)
        .unwrap_or(DEFAULT_WIDTH);

    let sep = if use_color {
        format!("{SEP_COLOR} │ {RESET}")
    } else {
        " │ ".to_string()
    };

    let line1 = join_fitting(&build_line1(payload, use_color), max_width, &sep);
    let line2_segments = build_line2(payload, use_color);

    if line2_segments.is_empty() {
        line1
    } else {
        let line2 = join_fitting(&line2_segments, max_width, &sep);
        if line2.is_empty() {
            line1
        } else {
            format!("{line1}\n{line2}")
        }
    }
}

fn paint(text: &str, color: &str, use_color: bool) -> String {
    if use_color {
        format!("{color}{text}{RESET}")
    } else {
        text.to_string()
    }
}

fn build_line1(p: &StatusPayload, use_color: bool) -> Vec<String> {
    let mut segs = Vec::new();

    // 1. Agent state badge
    segs.push(format_state(p, use_color));

    // 2. Model name
    if let Some(model) = &p.model {
        let name = model
            .display_name
            .as_deref()
            .or(model.id.as_deref())
            .unwrap_or("unknown");
        segs.push(paint(name, TEXT_PRIMARY, use_color));
    }

    // 3. Context window usage bar + tokens
    if let Some(ctx) = &p.context_window {
        if let Some(seg) = format_context(ctx, p.exceeds_200k_tokens.unwrap_or(false), use_color) {
            segs.push(seg);
        }
    }

    // 4. Cost consumed
    if let Some(cost) = &p.cost {
        if let Some(seg) = format_cost(cost, use_color) {
            segs.push(seg);
        }
    }

    // 5. Prompt cache hit rate (lowest priority on line 1)
    if let Some(ctx) = &p.context_window {
        if let Some(seg) = format_cache_hit(ctx, use_color) {
            segs.push(seg);
        }
    }

    segs
}

fn build_line2(p: &StatusPayload, use_color: bool) -> Vec<String> {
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

        let dir_painted = paint(name, SKY, use_color);
        let branch = git::current_branch(path);
        match branch {
            Some(b) => segs.push(format!(
                "{dir_painted} {}",
                paint(&format!("({b})"), EMERALD, use_color)
            )),
            None => segs.push(dir_painted),
        }
    }

    // 2. Active mode pills (cycle_mode, sandbox, vim)
    let mut pills = Vec::new();
    if let Some(mode) = p.cycle_mode.as_deref() {
        let pill = match mode {
            "plan" => paint("PLAN", BLUE, use_color),
            "auto" => paint("AUTO", YELLOW, use_color),
            "accept-edits" => paint("ACCEPT", VIOLET, use_color),
            other => paint(&other.to_uppercase(), MUTED, use_color),
        };
        pills.push(pill);
    }
    if p.sandbox.as_ref().and_then(|s| s.enabled).unwrap_or(false) {
        pills.push(paint("SANDBOX", EMERALD, use_color));
    }
    if let Some(vim_mode) = p.vim.as_ref().and_then(|v| v.mode.as_deref()) {
        pills.push(paint(&format!("VIM:{vim_mode}"), SKY, use_color));
    }
    if !pills.is_empty() {
        segs.push(pills.join(" "));
    }

    // 3. Lowest remaining quota bucket
    if let Some(quotas) = &p.quota {
        if let Some(seg) = format_quota(quotas, use_color) {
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
            let text = if running > 0 {
                format!("{running}/{} agents", subagents.len())
            } else {
                format!("{} agents", subagents.len())
            };
            activity.push(paint(&text, TEXT_SECONDARY, use_color));
        }
    }
    if let Some(tasks) = p.task_count.filter(|&n| n > 0) {
        let label = if tasks == 1 { "task" } else { "tasks" };
        activity.push(paint(
            &format!("{tasks} {label}"),
            TEXT_SECONDARY,
            use_color,
        ));
    }
    if let Some(artifacts) = p.artifact_count.filter(|&n| n > 0) {
        let label = if artifacts == 1 {
            "artifact"
        } else {
            "artifacts"
        };
        activity.push(paint(
            &format!("{artifacts} {label}"),
            TEXT_SECONDARY,
            use_color,
        ));
    }
    if let Some(queued) = p.pending_input_count.filter(|&n| n > 0) {
        activity.push(paint(&format!("{queued} queued"), YELLOW, use_color));
    }
    if !activity.is_empty() {
        let dot = paint(" · ", DOT_COLOR, use_color);
        segs.push(activity.join(&dot));
    }

    segs
}

fn format_state(p: &StatusPayload, use_color: bool) -> String {
    if p.tool_confirmation_pending.unwrap_or(false) {
        return paint("ASK", BRIGHT_YELLOW, use_color);
    }
    match p.agent_state.as_deref() {
        Some("idle") => paint("READY", EMERALD, use_color),
        Some("working") => paint("WORK", SKY, use_color),
        Some("tool_use") => paint("TOOL", YELLOW, use_color),
        Some("reviewing") => paint("REVIEW", VIOLET, use_color),
        Some("authenticating") => paint("AUTH", BLUE, use_color),
        Some("initializing") => paint("INIT", MUTED, use_color),
        Some("error") => paint("ERR", CORAL, use_color),
        Some(other) => paint(&other.to_uppercase(), MUTED, use_color),
        None => paint("AGY", MUTED, use_color),
    }
}

fn format_context(ctx: &ContextWindow, exceeds_200k: bool, use_color: bool) -> Option<String> {
    let pct = ctx.used_percentage.or_else(|| {
        let size = ctx.context_window_size.filter(|&s| s > 0)?;
        let used = ctx.total_input_tokens.unwrap_or(0) + ctx.total_output_tokens.unwrap_or(0);
        Some((used as f64 / size as f64) * 100.0)
    })?;

    let clamped = pct.clamp(0.0, 100.0);
    let (fill_color, empty_color) = if clamped >= 80.0 {
        (CORAL, BAR_EMPTY_CORAL)
    } else if clamped >= 60.0 {
        (YELLOW, BAR_EMPTY_YELLOW)
    } else {
        (EMERALD, BAR_EMPTY_EMERALD)
    };

    let bar = render_bar(clamped, 8, fill_color, empty_color, use_color);
    let warn = if exceeds_200k {
        paint("!", CORAL, use_color)
    } else {
        String::new()
    };

    let used_tokens = ctx.total_input_tokens.unwrap_or(0) + ctx.total_output_tokens.unwrap_or(0);
    let token_detail = match (used_tokens > 0, ctx.context_window_size.filter(|&s| s > 0)) {
        (_, Some(size)) => format!(
            " {}",
            paint(
                &format!("({}/{})", format_tokens(used_tokens), format_tokens(size)),
                MUTED,
                use_color
            )
        ),
        (true, None) => format!(
            " {}",
            paint(
                &format!("({})", format_tokens(used_tokens)),
                MUTED,
                use_color
            )
        ),
        (false, None) => String::new(),
    };

    let label = paint("ctx", MUTED, use_color);
    let open = paint("[", fill_color, use_color);
    let close_pct = paint(&format!("] {clamped:.1}%"), fill_color, use_color);

    Some(format!(
        "{label} {open}{bar}{close_pct}{warn}{token_detail}"
    ))
}

fn format_cache_hit(ctx: &ContextWindow, use_color: bool) -> Option<String> {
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
    Some(paint(&format!("cache {pct:.0}%"), SKY, use_color))
}

fn format_cost(cost: &CostInfo, use_color: bool) -> Option<String> {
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
        .map(|s| format!(" (+{} sub)", format_usd(s)))
        .unwrap_or_default();

    Some(paint(
        &format!("{prefix}{formatted}{sub}"),
        AMBER,
        use_color,
    ))
}

fn format_quota(quotas: &BTreeMap<String, QuotaBucket>, use_color: bool) -> Option<String> {
    let best = quotas
        .iter()
        .filter(|(_, q)| !q.disabled.unwrap_or(false))
        .filter_map(|(k, q)| q.remaining_fraction.map(|f| (f, k.as_str(), q)))
        .min_by(|a, b| a.0.total_cmp(&b.0));

    let (frac, key, bucket) = best?;
    let pct = (frac * 100.0).clamp(0.0, 100.0);
    let color = if pct < 20.0 {
        CORAL
    } else if pct < 50.0 {
        YELLOW
    } else {
        EMERALD
    };

    let label = match quota_window_label(key) {
        Some(window) => format!("quota {window} {pct:.0}%"),
        None => format!("quota {pct:.0}%"),
    };

    let reset = bucket
        .reset_in_seconds
        .filter(|&s| s > 0)
        .map(|s| {
            format!(
                " {}",
                paint(&format!("({})", format_duration(s)), MUTED, use_color)
            )
        })
        .unwrap_or_default();

    Some(format!("{}{reset}", paint(&label, color, use_color)))
}

fn quota_window_label(bucket_key: &str) -> Option<&'static str> {
    let key = bucket_key.to_ascii_lowercase();
    if key.contains("weekly") || key.contains("week") || contains_token(&key, "7d") {
        Some("weekly")
    } else if [
        "5h",
        "5hr",
        "5hrs",
        "5hour",
        "5hours",
        "5-hour",
        "5-hours",
        "5_hour",
        "5_hours",
        "five-hour",
        "five-hours",
        "five_hour",
        "five_hours",
        "fivehour",
        "fivehours",
    ]
    .iter()
    .any(|tok| contains_token(&key, tok))
        || (key.ends_with("5h")
            && !key[..key.len() - 2]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_digit()))
    {
        Some("5h")
    } else {
        None
    }
}

fn contains_token(haystack: &str, needle: &str) -> bool {
    haystack.match_indices(needle).any(|(idx, _)| {
        let before_ok = haystack[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        let after_ok = haystack[idx + needle.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        before_ok && after_ok
    })
}

fn render_bar(
    pct: f64,
    width: usize,
    fill_color: &str,
    empty_color: &str,
    use_color: bool,
) -> String {
    let filled = ((pct / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    let empty = width - filled;

    if !use_color {
        return format!("{}{}", "█".repeat(filled), "░".repeat(empty));
    }

    let mut out = String::new();
    if filled > 0 {
        out.push_str(fill_color);
        out.push_str(&BAR_SEGMENT.repeat(filled));
        out.push_str(RESET);
    }
    if empty > 0 {
        out.push_str(empty_color);
        out.push_str(&BAR_SEGMENT.repeat(empty));
        out.push_str(RESET);
    }
    out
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
fn join_fitting(segments: &[String], max_width: usize, sep: &str) -> String {
    let sep_width = visible_width(sep);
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
            out.push_str(sep);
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
        let output = render_with_color(&payload, true);
        assert!(output.contains("AGY"));
    }

    #[test]
    fn renders_full_sample_payload() {
        let raw = include_str!("../testdata/sample.json");
        let payload: StatusPayload = serde_json::from_str(raw).expect("valid sample json");
        let output = render_with_color(&payload, true);
        let lines: Vec<&str> = output.lines().collect();

        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("READY"));
        assert!(lines[0].contains("Gemini Neon (Medium)"));
        assert!(lines[0].contains("14.2%"));
        assert!(lines[0].contains("(149k/1.0M)"));
        assert!(lines[0].contains("$0.42 (+$0.09 sub)"));
        assert!(lines[0].contains("cache 25%"));

        assert!(lines[1].contains("agy-toolbar"));
        assert!(lines[1].contains("PLAN"));
        assert!(lines[1].contains("quota weekly 94%"));
        assert!(lines[1].contains("(6d11h)"));
        assert!(lines[1].contains("1/2 agents"));
        assert!(lines[1].contains("1 task"));
        assert!(lines[1].contains("2 artifacts"));
    }

    #[test]
    fn formats_quota_window_for_weekly_and_five_hour_buckets() {
        let mut quotas = BTreeMap::new();
        quotas.insert(
            "gemini-weekly".to_string(),
            QuotaBucket {
                remaining_fraction: Some(0.85),
                reset_in_seconds: Some(560_580),
                ..Default::default()
            },
        );
        quotas.insert(
            "gemini-5h".to_string(),
            QuotaBucket {
                remaining_fraction: Some(0.42),
                reset_in_seconds: Some(11_520),
                ..Default::default()
            },
        );

        let five_hour = format_quota(&quotas, false).expect("quota segment");
        assert_eq!(five_hour, "quota 5h 42% (3h12m)");

        quotas.get_mut("gemini-5h").unwrap().remaining_fraction = Some(0.95);
        let weekly = format_quota(&quotas, false).expect("quota segment");
        assert_eq!(weekly, "quota weekly 85% (6d11h)");

        assert_eq!(quota_window_label("3p-5h"), Some("5h"));
        assert_eq!(quota_window_label("claude-5-hour"), Some("5h"));
        assert_eq!(quota_window_label("gemini-weekly"), Some("weekly"));
        assert_eq!(quota_window_label("gemini-15h"), None);
        assert_eq!(quota_window_label("custom-pool"), None);
    }

    #[test]
    fn renders_zero_context_bar_with_recessed_empty_slots_and_capacity() {
        let payload = StatusPayload {
            agent_state: Some("idle".into()),
            context_window: Some(ContextWindow {
                total_input_tokens: Some(0),
                total_output_tokens: Some(0),
                context_window_size: Some(1_048_576),
                used_percentage: Some(0.0),
                ..Default::default()
            }),
            ..Default::default()
        };

        let colored = render_with_color(&payload, true);
        assert!(colored.contains(BAR_EMPTY_EMERALD));
        assert!(colored.contains("0.0%"));
        assert!(colored.contains("(0/1.0M)"));

        let plain = render_with_color(&payload, false);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("[░░░░░░░░] 0.0% (0/1.0M)"));
    }

    #[test]
    fn respects_narrow_terminal_width() {
        let raw = include_str!("../testdata/sample.json");
        let mut payload: StatusPayload = serde_json::from_str(raw).expect("valid sample json");
        payload.terminal_width = Some(60);

        let output = render_with_color(&payload, true);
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
