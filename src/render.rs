use crate::anim::{self, AnimMode, SpinnerStyle};
use crate::config::ToolbarConfig;
use crate::git;
use crate::payload::{ContextWindow, CostInfo, QuotaBucket, StatusPayload};
use crate::state::DeltaFlash;
use crate::theme::{self, Color, Palette};
use std::collections::BTreeMap;
use std::env;
use std::path::Path;

const RESET: &str = "\x1b[0m";
const BAR_SEGMENT: &str = "▉"; // 7/8 left block creates crisp 1/8 hairline gaps between cells
const SMOOTH_BLOCKS: [char; 8] = ['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];
const DEFAULT_WIDTH: usize = 120;
const SPLIT_MIN_GAP: usize = 3;
const COMPACT_BRANCH_MAX_CHARS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayoutMode {
    Left,
    Split,
}

impl LayoutMode {
    fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "split" => Self::Split,
            _ => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetailLevel {
    Full,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChromeStyle {
    Minimal,
    Capsules,
    Ascii,
    Compact,
}

impl ChromeStyle {
    fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "capsules" | "capsule" | "pill" => Self::Capsules,
            "ascii" => Self::Ascii,
            "compact" => Self::Compact,
            _ => Self::Minimal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarStyle {
    Line,
    Blocks,
    Smooth,
    Parallelogram,
    Dots,
}

impl BarStyle {
    fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "blocks" | "block" => Self::Blocks,
            "smooth" => Self::Smooth,
            "parallelogram" => Self::Parallelogram,
            "dots" => Self::Dots,
            "line" | "thin" => Self::Line,
            _ => Self::Line,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IconSet {
    None,
    Unicode,
    Nerd,
}

impl IconSet {
    fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "unicode" => Self::Unicode,
            "nerd" => Self::Nerd,
            _ => Self::None,
        }
    }
}

struct RenderCtx<'a> {
    palette: &'a Palette,
    use_color: bool,
    style: ChromeStyle,
    layout: LayoutMode,
    bar: BarStyle,
    icons: IconSet,
    anim_mode: AnimMode,
    spinner: SpinnerStyle,
    urgent_blink: bool,
    tick: u64,
    flash: &'a DeltaFlash,
}

impl<'a> RenderCtx<'a> {
    fn paint(&self, text: &str, color: Color) -> String {
        if !self.use_color {
            return text.to_string();
        }
        let code = color.fg();
        if code.is_empty() {
            text.to_string()
        } else {
            format!("{code}{text}{RESET}")
        }
    }

    fn paint_bold(&self, text: &str, color: Color) -> String {
        if !self.use_color {
            return text.to_string();
        }
        format!("\x1b[1m{}{text}{RESET}", color.fg())
    }

    fn paint_dim(&self, text: &str, color: Color) -> String {
        if !self.use_color {
            return text.to_string();
        }
        format!("\x1b[2m{}{text}{RESET}", color.fg())
    }

    fn paint_pill(&self, text: &str, fg: Color, bg: Color) -> String {
        if !self.use_color {
            return format!("[{text}]");
        }
        if self.icons == IconSet::Nerd {
            let cap_fg = bg.fg();
            let fg_code = fg.fg();
            let bg_code = bg.bg();
            format!(
                "{cap_fg}\u{e0b6}{RESET}{bg_code}{fg_code}\x1b[1m{text}{RESET}{cap_fg}\u{e0b4}{RESET}"
            )
        } else {
            format!("{}{}\x1b[1m {text} {RESET}", bg.bg(), fg.fg())
        }
    }

    fn separator(&self) -> String {
        match self.style {
            ChromeStyle::Capsules => self.paint_dim(" · ", self.palette.divider),
            ChromeStyle::Ascii => self.paint_dim(" // ", self.palette.divider),
            ChromeStyle::Minimal | ChromeStyle::Compact => {
                self.paint_dim(" │ ", self.palette.divider)
            }
        }
    }

    fn can_shimmer(&self) -> bool {
        self.anim_mode == AnimMode::Full && !self.palette.is_ansi16 && self.use_color
    }

    fn can_blink(&self) -> bool {
        self.urgent_blink && self.anim_mode != AnimMode::Off && self.use_color
    }

    fn icon(&self, key: &str) -> &'static str {
        match self.icons {
            IconSet::None => "",
            IconSet::Unicode => match key {
                "model" => "◆ ",
                "workspace" => "",
                "branch" => "› ",
                "ctx" => "◧ ",
                "cache" => "↯ ",
                "quota" => "◕ ",
                "git_op" => "↻ ",
                "effort" => "≡ ",
                "title" => "» ",
                "plan" => "★ ",
                "agents" => "◈ ",
                "tasks" => "▪ ",
                "artifacts" => "▫ ",
                "queued" => "» ",
                _ => "",
            },
            IconSet::Nerd => match key {
                "model" => "\u{f06a9} ",
                "workspace" => "\u{f07b} ",
                "branch" => "\u{e725} ",
                "ctx" => "\u{f2db} ",
                "cache" => "\u{f0e7} ",
                "quota" => "\u{f200} ",
                "git_op" => "\u{e728} ",
                "effort" => "\u{f0e4} ",
                "title" => "\u{f075} ",
                "plan" => "\u{f005} ",
                "agents" => "\u{f0c0} ",
                "tasks" => "\u{f0ae} ",
                "artifacts" => "\u{f15c} ",
                "queued" => "\u{f01c} ",
                _ => "",
            },
        }
    }

    fn state_icon(&self, raw_state: &str, ask_pending: bool) -> &'static str {
        match self.icons {
            IconSet::None => "",
            IconSet::Unicode => {
                if ask_pending {
                    "▲ "
                } else {
                    match raw_state {
                        "idle" => "● ",
                        "working" => "◐ ",
                        "tool_use" => "◆ ",
                        "reviewing" => "◈ ",
                        "authenticating" => "▪ ",
                        "initializing" => "○ ",
                        "error" => "✕ ",
                        _ => "",
                    }
                }
            }
            IconSet::Nerd => {
                if ask_pending {
                    "\u{f059} "
                } else {
                    match raw_state {
                        "idle" => "\u{f00c} ",
                        "working" => "\u{f110} ",
                        "tool_use" => "\u{f0ad} ",
                        "reviewing" => "\u{f06e} ",
                        "authenticating" => "\u{f023} ",
                        "initializing" => "\u{f192} ",
                        "error" => "\u{f00d} ",
                        _ => "",
                    }
                }
            }
        }
    }

    fn mode_icon(&self, mode_key: &str) -> &'static str {
        match self.icons {
            IconSet::Nerd => match mode_key {
                "plan" => "\u{f14e} ",
                "auto" => "\u{f135} ",
                "accept-edits" => "\u{f040} ",
                "sandbox" => "\u{f132} ",
                "vim" => "\u{e62b} ",
                _ => "",
            },
            IconSet::None | IconSet::Unicode => "",
        }
    }
}

/// Renders the two-line (or single-line fallback) ANSI status bar for `agy`.
#[allow(dead_code)]
pub fn render(payload: &StatusPayload) -> String {
    let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let cfg = ToolbarConfig {
        no_color,
        ..ToolbarConfig::default()
    };
    render_with_config(payload, &cfg, 0, &DeltaFlash::default())
}

/// Renders the status bar with explicit color toggle using default theme and layout.
#[allow(dead_code)]
pub fn render_with_color(payload: &StatusPayload, use_color: bool) -> String {
    let cfg = ToolbarConfig {
        no_color: !use_color,
        ..ToolbarConfig::default()
    };
    render_with_config(payload, &cfg, 0, &DeltaFlash::default())
}

/// Renders the status bar using full configuration, theme resolution, animation tick, and flashes.
pub fn render_with_config(
    payload: &StatusPayload,
    cfg: &ToolbarConfig,
    tick: u64,
    flash: &DeltaFlash,
) -> String {
    let term = env::var("TERM").ok();
    render_with_config_and_term(payload, cfg, tick, flash, term.as_deref())
}

fn render_with_config_and_term(
    payload: &StatusPayload,
    cfg: &ToolbarConfig,
    tick: u64,
    flash: &DeltaFlash,
    term: Option<&str>,
) -> String {
    render_with_config_and_caps(payload, cfg, tick, flash, term, theme::supports_truecolor())
}

fn render_with_config_and_caps(
    payload: &StatusPayload,
    cfg: &ToolbarConfig,
    tick: u64,
    flash: &DeltaFlash,
    term: Option<&str>,
    truecolor: bool,
) -> String {
    let explicit_width = payload.terminal_width.filter(|&w| w > 0);
    let max_width = explicit_width.unwrap_or(DEFAULT_WIDTH);

    let model_id = payload
        .model
        .as_ref()
        .and_then(|m| m.id.as_deref())
        .unwrap_or("");
    let model_display = payload
        .model
        .as_ref()
        .and_then(|m| m.display_name.as_deref())
        .unwrap_or("");

    let palette = theme::resolve(&cfg.theme, model_id, model_display, &cfg.colors, truecolor);

    let anim_mode = anim::effective_mode(AnimMode::from_str_lossy(&cfg.anim), cfg.no_color, term);

    let ctx = RenderCtx {
        palette: &palette,
        use_color: !cfg.no_color,
        style: ChromeStyle::from_str_lossy(&cfg.style),
        layout: LayoutMode::from_str_lossy(&cfg.layout),
        bar: BarStyle::from_str_lossy(&cfg.bar),
        icons: IconSet::from_str_lossy(&cfg.icons),
        anim_mode,
        spinner: SpinnerStyle::from_str_lossy(&cfg.spinner),
        urgent_blink: cfg.urgent_blink,
        tick,
        flash,
    };

    let sep = ctx.separator();
    let use_split = ctx.layout == LayoutMode::Split
        && explicit_width.is_some()
        && ctx.style != ChromeStyle::Compact;

    let build_l1 = |detail: DetailLevel| match &cfg.line1 {
        Some(keys) => build_custom_line_parts(payload, keys, &ctx, detail),
        None => build_line1_parts(payload, &ctx, detail),
    };
    let build_l2 = |detail: DetailLevel| match &cfg.line2 {
        Some(keys) => build_custom_line_parts(payload, keys, &ctx, detail),
        None => build_line2_parts(payload, &ctx, detail),
    };

    let output = if ctx.style == ChromeStyle::Compact {
        render_compact_single_line(&build_l1, &build_l2, max_width, &sep)
    } else {
        let line1 = render_responsive_line(&build_l1, max_width, &sep, use_split);
        let line2 = render_responsive_line(&build_l2, max_width, &sep, use_split);
        if line2.is_empty() {
            line1
        } else {
            format!("{line1}\n{line2}")
        }
    };

    if cfg.no_color {
        strip_ansi(&output)
    } else {
        output
    }
}

struct LineParts {
    left: Vec<String>,
    right: Vec<String>,
}

impl LineParts {
    fn into_merged(mut self) -> Vec<String> {
        self.left.extend(self.right);
        self.left
    }
}

fn joined_width(segs: &[String], sep_width: usize) -> usize {
    if segs.is_empty() {
        0
    } else {
        segs.iter().map(|s| visible_width(s)).sum::<usize>() + sep_width * (segs.len() - 1)
    }
}

fn render_compact_single_line(
    build_l1: &dyn Fn(DetailLevel) -> LineParts,
    build_l2: &dyn Fn(DetailLevel) -> LineParts,
    max_width: usize,
    sep: &str,
) -> String {
    let sep_w = visible_width(sep);
    let mut full = build_l1(DetailLevel::Full).into_merged();
    full.extend(build_l2(DetailLevel::Full).into_merged());
    if joined_width(&full, sep_w) <= max_width {
        return full.join(sep);
    }

    let mut compact = build_l1(DetailLevel::Compact).into_merged();
    compact.extend(build_l2(DetailLevel::Compact).into_merged());
    join_fitting(&compact, max_width, sep)
}

fn render_responsive_line(
    build: &dyn Fn(DetailLevel) -> LineParts,
    max_width: usize,
    sep: &str,
    use_split: bool,
) -> String {
    let sep_w = visible_width(sep);
    let full = build(DetailLevel::Full);
    if full.left.is_empty() && full.right.is_empty() {
        return String::new();
    }

    if use_split && !full.left.is_empty() && !full.right.is_empty() {
        let lw = joined_width(&full.left, sep_w);
        let rw = joined_width(&full.right, sep_w);
        if lw + SPLIT_MIN_GAP + rw <= max_width {
            let pad = " ".repeat(max_width - lw - rw);
            return format!("{}{pad}{}", full.left.join(sep), full.right.join(sep));
        }

        let compact = build(DetailLevel::Compact);
        if !compact.left.is_empty() && !compact.right.is_empty() {
            let clw = joined_width(&compact.left, sep_w);
            let crw = joined_width(&compact.right, sep_w);
            if clw + SPLIT_MIN_GAP + crw <= max_width {
                let pad = " ".repeat(max_width - clw - crw);
                return format!("{}{pad}{}", compact.left.join(sep), compact.right.join(sep));
            }
        }
        return join_fitting(&compact.into_merged(), max_width, sep);
    }

    let full_all = full.into_merged();
    if joined_width(&full_all, sep_w) <= max_width {
        return full_all.join(sep);
    }

    let compact_all = build(DetailLevel::Compact).into_merged();
    join_fitting(&compact_all, max_width, sep)
}

fn build_line1_parts(p: &StatusPayload, ctx: &RenderCtx<'_>, detail: DetailLevel) -> LineParts {
    let mut left = Vec::new();
    let mut right = Vec::new();
    left.push(format_state(p, ctx));

    if let Some(seg) = format_model(p, ctx) {
        left.push(seg);
    }
    if let Some(c) = &p.context_window {
        if let Some(seg) = format_context(c, p.exceeds_200k_tokens.unwrap_or(false), ctx, detail) {
            left.push(seg);
        }
    }
    if let Some(cost) = &p.cost {
        if let Some(seg) = format_cost(cost, ctx, detail) {
            right.push(seg);
        }
    }
    if let Some(c) = &p.context_window {
        if let Some(seg) = format_cache_hit(c, ctx) {
            right.push(seg);
        }
    }

    LineParts { left, right }
}

fn build_line2_parts(p: &StatusPayload, ctx: &RenderCtx<'_>, detail: DetailLevel) -> LineParts {
    let mut left = Vec::new();
    let mut right = Vec::new();

    if let Some(seg) = format_workspace_with_git(p, ctx, detail) {
        left.push(seg);
    }
    if let Some(seg) = format_modes(p, ctx) {
        left.push(seg);
    }
    if let Some(quotas) = &p.quota {
        if let Some(seg) = format_quota(quotas, ctx, detail) {
            right.push(seg);
        }
    }
    if let Some(seg) = format_activity(p, ctx, detail) {
        right.push(seg);
    }

    LineParts { left, right }
}

fn is_secondary_telemetry_key(key: &str) -> bool {
    matches!(key, "cost" | "cache" | "quota" | "agents")
}

fn build_custom_line_parts(
    p: &StatusPayload,
    keys: &[String],
    ctx: &RenderCtx<'_>,
    detail: DetailLevel,
) -> LineParts {
    let mut items: Vec<(String, String)> = Vec::new();
    for raw in keys {
        let key = raw.trim().to_ascii_lowercase();
        let seg = match key.as_str() {
            "state" => Some(format_state(p, ctx)),
            "mode" => format_modes(p, ctx),
            "model" => format_model(p, ctx),
            "effort" => format_effort(p, ctx),
            "plan_tier" => format_plan_tier(p, ctx),
            "workspace" => format_workspace_only(p, ctx),
            "branch" => format_branch_only(p, ctx, detail),
            "git_op" => format_git_op(p, ctx),
            "title" => format_title(p, ctx),
            "ctx" => p.context_window.as_ref().and_then(|c| {
                format_context(c, p.exceeds_200k_tokens.unwrap_or(false), ctx, detail)
            }),
            "cache" => p
                .context_window
                .as_ref()
                .and_then(|c| format_cache_hit(c, ctx)),
            "agents" => format_activity(p, ctx, detail),
            "cost" => p.cost.as_ref().and_then(|c| format_cost(c, ctx, detail)),
            "quota" => p.quota.as_ref().and_then(|q| format_quota(q, ctx, detail)),
            _ => None,
        };
        if let Some(s) = seg {
            items.push((key, s));
        }
    }

    if ctx.layout != LayoutMode::Split || items.len() < 2 {
        return LineParts {
            left: items.into_iter().map(|(_, s)| s).collect(),
            right: Vec::new(),
        };
    }

    let mut split_at = items.len();
    while split_at > 1 && is_secondary_telemetry_key(&items[split_at - 1].0) {
        split_at -= 1;
    }

    let right_items = items.split_off(split_at);
    LineParts {
        left: items.into_iter().map(|(_, s)| s).collect(),
        right: right_items.into_iter().map(|(_, s)| s).collect(),
    }
}

fn workspace_dir(p: &StatusPayload) -> Option<&str> {
    p.workspace
        .as_ref()
        .and_then(|w| w.current_dir.as_deref().or(w.project_dir.as_deref()))
        .or(p.cwd.as_deref())
}

fn compact_branch_name(branch: &str, detail: DetailLevel) -> String {
    if detail == DetailLevel::Compact && branch.chars().count() > COMPACT_BRANCH_MAX_CHARS {
        let mut s: String = branch.chars().take(COMPACT_BRANCH_MAX_CHARS - 1).collect();
        s.push('…');
        s
    } else {
        branch.to_string()
    }
}

fn format_worktree_badge(ctx: &RenderCtx<'_>, detail: DetailLevel) -> String {
    let label = if ctx.style == ChromeStyle::Ascii {
        "[wt]"
    } else {
        match (ctx.icons, detail) {
            (IconSet::None, _) => "[wt]",
            (IconSet::Unicode, DetailLevel::Full) => "⇄ wt",
            (IconSet::Unicode, DetailLevel::Compact) => "⇄",
            (IconSet::Nerd, DetailLevel::Full) => "\u{f126} wt",
            (IconSet::Nerd, DetailLevel::Compact) => "\u{f126}",
        }
    };
    ctx.paint_dim(label, ctx.palette.muted)
}

fn format_workspace_with_git(
    p: &StatusPayload,
    ctx: &RenderCtx<'_>,
    detail: DetailLevel,
) -> Option<String> {
    let dir = workspace_dir(p)?;
    let path = Path::new(dir);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(dir);

    let dir_painted = ctx.paint_bold(
        &format!("{}{name}", ctx.icon("workspace")),
        ctx.palette.workspace,
    );
    let branch = git::current_branch(path).map(|b| compact_branch_name(&b, detail));
    let mut seg = match branch {
        Some(b) => match ctx.icons {
            IconSet::None => format!(
                "{dir_painted} {}",
                ctx.paint(&format!("({b})"), ctx.palette.branch)
            ),
            IconSet::Unicode => format!(
                "{dir_painted} {}{}",
                ctx.paint_dim("› ", ctx.palette.divider),
                ctx.paint(&b, ctx.palette.branch)
            ),
            IconSet::Nerd => format!(
                "{dir_painted}  {}",
                ctx.paint(&format!("{}{b}", ctx.icon("branch")), ctx.palette.branch)
            ),
        },
        None => dir_painted,
    };

    if git::is_linked_worktree(path) {
        seg.push(' ');
        seg.push_str(&format_worktree_badge(ctx, detail));
    }

    if let Some(op) = git::git_operation(dir) {
        let badge = format!("{}{op}", ctx.icon("git_op"));
        let rendered = match ctx.style {
            ChromeStyle::Capsules => {
                ctx.paint_pill(&badge, ctx.palette.pill_ask_fg, ctx.palette.pill_ask_bg)
            }
            ChromeStyle::Ascii => ctx.paint(&format!("[{badge}]"), ctx.palette.warn),
            ChromeStyle::Minimal | ChromeStyle::Compact => ctx.paint(&badge, ctx.palette.warn),
        };
        seg.push(' ');
        seg.push_str(&rendered);
    }

    Some(seg)
}

fn format_workspace_only(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let dir = workspace_dir(p)?;
    let path = Path::new(dir);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(dir);
    Some(ctx.paint_bold(
        &format!("{}{name}", ctx.icon("workspace")),
        ctx.palette.workspace,
    ))
}

fn format_branch_only(
    p: &StatusPayload,
    ctx: &RenderCtx<'_>,
    detail: DetailLevel,
) -> Option<String> {
    let dir = workspace_dir(p)?;
    let path = Path::new(dir);
    let branch = compact_branch_name(&git::current_branch(path)?, detail);
    let mut seg = ctx.paint(
        &format!("{}{branch}", ctx.icon("branch")),
        ctx.palette.branch,
    );
    if git::is_linked_worktree(path) {
        seg.push(' ');
        seg.push_str(&format_worktree_badge(ctx, detail));
    }
    Some(seg)
}

fn format_git_op(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let dir = workspace_dir(p)?;
    let op = git::git_operation(dir)?;
    let label = format!("{}{op}", ctx.icon("git_op"));
    Some(match ctx.style {
        ChromeStyle::Capsules => {
            ctx.paint_pill(&label, ctx.palette.pill_ask_fg, ctx.palette.pill_ask_bg)
        }
        ChromeStyle::Ascii => ctx.paint(&format!("[{label}]"), ctx.palette.warn),
        ChromeStyle::Minimal | ChromeStyle::Compact => ctx.paint(&label, ctx.palette.warn),
    })
}

fn format_model(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let model = p.model.as_ref()?;
    let name = model
        .display_name
        .as_deref()
        .or(model.id.as_deref())
        .unwrap_or("unknown");
    let text = format!("{}{name}", ctx.icon("model"));

    let state = p.agent_state.as_deref().unwrap_or("");
    if ctx.can_shimmer() && matches!(state, "working" | "tool_use") {
        if let (Some(base), Some(highlight)) =
            (ctx.palette.text_primary.rgb(), ctx.palette.state_work.rgb())
        {
            return Some(anim::shimmer_text(&text, base, highlight, ctx.tick));
        }
    }
    Some(ctx.paint(&text, ctx.palette.text_primary))
}

fn format_effort(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let effort = p
        .model
        .as_ref()
        .and_then(|m| m.effort.as_deref())
        .filter(|s| !s.is_empty())?;
    Some(ctx.paint(
        &format!("{}{effort}", ctx.icon("effort")),
        ctx.palette.text_secondary,
    ))
}

fn format_plan_tier(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let tier = p.plan_tier.as_deref().filter(|s| !s.is_empty())?;
    Some(ctx.paint(
        &format!("{}{tier}", ctx.icon("plan")),
        ctx.palette.text_secondary,
    ))
}

fn format_title(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let title = p.conversation_title.as_deref().filter(|s| !s.is_empty())?;
    Some(ctx.paint(&format!("{}{title}", ctx.icon("title")), ctx.palette.muted))
}

fn format_modes(p: &StatusPayload, ctx: &RenderCtx<'_>) -> Option<String> {
    let mut pills = Vec::new();
    if let Some(mode) = p.cycle_mode.as_deref() {
        let (base_label, color) = match mode {
            "plan" => ("PLAN".to_string(), ctx.palette.state_auth),
            "auto" => ("AUTO".to_string(), ctx.palette.warn),
            "accept-edits" => ("ACCEPT".to_string(), ctx.palette.state_review),
            other => (other.to_uppercase(), ctx.palette.muted),
        };
        let label = format!("{}{base_label}", ctx.mode_icon(mode));
        pills.push(render_mode_pill(&label, color, ctx));
    }
    if p.sandbox.as_ref().and_then(|s| s.enabled).unwrap_or(false) {
        let label = format!("{}SANDBOX", ctx.mode_icon("sandbox"));
        pills.push(render_mode_pill(&label, ctx.palette.healthy, ctx));
    }
    if let Some(vim_mode) = p.vim.as_ref().and_then(|v| v.mode.as_deref()) {
        let label = format!("{}VIM:{vim_mode}", ctx.mode_icon("vim"));
        pills.push(render_mode_pill(&label, ctx.palette.state_work, ctx));
    }
    if pills.is_empty() {
        None
    } else {
        Some(pills.join(" "))
    }
}

fn render_mode_pill(label: &str, color: Color, ctx: &RenderCtx<'_>) -> String {
    match ctx.style {
        ChromeStyle::Capsules => {
            ctx.paint_pill(label, ctx.palette.pill_mode_fg, ctx.palette.pill_mode_bg)
        }
        ChromeStyle::Ascii => ctx.paint(&format!("[{label}]"), color),
        ChromeStyle::Minimal | ChromeStyle::Compact => ctx.paint(label, color),
    }
}

fn format_activity(p: &StatusPayload, ctx: &RenderCtx<'_>, detail: DetailLevel) -> Option<String> {
    let mut activity = Vec::new();
    if let Some(subagents) = &p.subagents {
        if !subagents.is_empty() {
            let running = subagents
                .iter()
                .filter(|s| s.status.as_deref() == Some("running"))
                .count();
            let count = if running > 0 {
                format!("{running}/{}", subagents.len())
            } else {
                subagents.len().to_string()
            };
            let mut text = match (ctx.icons, detail) {
                (IconSet::Nerd, _) | (IconSet::Unicode, DetailLevel::Compact) => {
                    format!("{}{count}", ctx.icon("agents"))
                }
                (IconSet::Unicode, DetailLevel::Full) => {
                    format!("{}{count} agents", ctx.icon("agents"))
                }
                (IconSet::None, DetailLevel::Full) => format!("{count} agents"),
                (IconSet::None, DetailLevel::Compact) => format!("{count}ag"),
            };
            if running > 0 && ctx.anim_mode != AnimMode::Off {
                text.push(' ');
                text.push_str(anim::equalizer_frame(ctx.tick));
            }
            let mut seg = ctx.paint(&text, ctx.palette.text_secondary);
            if ctx.flash.subagent_completed {
                seg.push(' ');
                seg.push_str(&ctx.paint("✓", ctx.palette.healthy));
            }
            activity.push(seg);
        }
    }
    if let Some(tasks) = p.task_count.filter(|&n| n > 0) {
        let label = if tasks == 1 { "task" } else { "tasks" };
        let text = match (ctx.icons, detail) {
            (IconSet::Nerd, _) | (IconSet::Unicode, DetailLevel::Compact) => {
                format!("{}{tasks}", ctx.icon("tasks"))
            }
            (IconSet::Unicode, DetailLevel::Full) => {
                format!("{}{tasks} {label}", ctx.icon("tasks"))
            }
            (IconSet::None, DetailLevel::Full) => format!("{tasks} {label}"),
            (IconSet::None, DetailLevel::Compact) => format!("{tasks}t"),
        };
        activity.push(ctx.paint(&text, ctx.palette.text_secondary));
    }
    if let Some(artifacts) = p.artifact_count.filter(|&n| n > 0) {
        let label = if artifacts == 1 {
            "artifact"
        } else {
            "artifacts"
        };
        let text = match (ctx.icons, detail) {
            (IconSet::Nerd, _) | (IconSet::Unicode, DetailLevel::Compact) => {
                format!("{}{artifacts}", ctx.icon("artifacts"))
            }
            (IconSet::Unicode, DetailLevel::Full) => {
                format!("{}{artifacts} {label}", ctx.icon("artifacts"))
            }
            (IconSet::None, DetailLevel::Full) => format!("{artifacts} {label}"),
            (IconSet::None, DetailLevel::Compact) => format!("{artifacts}a"),
        };
        activity.push(ctx.paint(&text, ctx.palette.text_secondary));
    }
    if let Some(queued) = p.pending_input_count.filter(|&n| n > 0) {
        let text = match (ctx.icons, detail) {
            (IconSet::Nerd, _) | (IconSet::Unicode, DetailLevel::Compact) => {
                format!("{}{queued}", ctx.icon("queued"))
            }
            (IconSet::Unicode, DetailLevel::Full) => {
                format!("{}{queued} queued", ctx.icon("queued"))
            }
            (IconSet::None, DetailLevel::Full) => format!("{queued} queued"),
            (IconSet::None, DetailLevel::Compact) => format!("{queued}q"),
        };
        activity.push(ctx.paint(&text, ctx.palette.warn));
    }
    if activity.is_empty() {
        None
    } else {
        let dot = ctx.paint_dim(" · ", ctx.palette.dot);
        Some(activity.join(&dot))
    }
}

fn format_state(p: &StatusPayload, ctx: &RenderCtx<'_>) -> String {
    let ask_pending = p.tool_confirmation_pending.unwrap_or(false);
    let raw_state = p.agent_state.as_deref().unwrap_or("");

    let (label, fg, pill_fg, pill_bg, is_urgent) = if ask_pending {
        (
            "ASK".to_string(),
            ctx.palette.state_ask,
            ctx.palette.pill_ask_fg,
            ctx.palette.pill_ask_bg,
            true,
        )
    } else {
        match raw_state {
            "idle" => {
                let text = if let Some(ms) = ctx.flash.turn_duration_ms {
                    format!("✓ READY ({:.1}s)", ms as f64 / 1000.0)
                } else {
                    "READY".to_string()
                };
                (
                    text,
                    ctx.palette.state_ready,
                    ctx.palette.pill_ready_fg,
                    ctx.palette.pill_ready_bg,
                    false,
                )
            }
            "working" => (
                "WORK".to_string(),
                ctx.palette.state_work,
                ctx.palette.pill_work_fg,
                ctx.palette.pill_work_bg,
                false,
            ),
            "tool_use" => (
                "TOOL".to_string(),
                ctx.palette.state_tool,
                ctx.palette.pill_tool_fg,
                ctx.palette.pill_tool_bg,
                false,
            ),
            "reviewing" => (
                "REVIEW".to_string(),
                ctx.palette.state_review,
                ctx.palette.pill_review_fg,
                ctx.palette.pill_review_bg,
                false,
            ),
            "authenticating" => (
                "AUTH".to_string(),
                ctx.palette.state_auth,
                ctx.palette.pill_auth_fg,
                ctx.palette.pill_auth_bg,
                false,
            ),
            "initializing" => (
                "INIT".to_string(),
                ctx.palette.muted,
                ctx.palette.pill_mode_fg,
                ctx.palette.pill_mode_bg,
                false,
            ),
            "error" => (
                "ERR".to_string(),
                ctx.palette.state_err,
                ctx.palette.pill_err_fg,
                ctx.palette.pill_err_bg,
                true,
            ),
            "" => (
                "AGY".to_string(),
                ctx.palette.muted,
                ctx.palette.pill_mode_fg,
                ctx.palette.pill_mode_bg,
                false,
            ),
            other => (
                other.to_uppercase(),
                ctx.palette.muted,
                ctx.palette.pill_mode_fg,
                ctx.palette.pill_mode_bg,
                false,
            ),
        }
    };

    let display =
        if !ask_pending && ctx.anim_mode != AnimMode::Off && anim::is_active_state(raw_state) {
            format!("{} {label}", anim::spinner_frame(ctx.spinner, ctx.tick))
        } else if !ask_pending && raw_state == "idle" && ctx.flash.turn_duration_ms.is_some() {
            label
        } else {
            format!("{}{label}", ctx.state_icon(raw_state, ask_pending))
        };

    let rendered = match ctx.style {
        ChromeStyle::Capsules => ctx.paint_pill(&display, pill_fg, pill_bg),
        ChromeStyle::Ascii => ctx.paint_bold(&format!("[{display}]"), fg),
        ChromeStyle::Minimal | ChromeStyle::Compact => {
            if !ask_pending && ctx.can_shimmer() && matches!(raw_state, "working" | "tool_use") {
                if let (Some(base), Some(hi)) = (fg.rgb(), ctx.palette.text_primary.rgb()) {
                    anim::shimmer_text(&display, base, hi, ctx.tick)
                } else {
                    ctx.paint_bold(&display, fg)
                }
            } else {
                ctx.paint_bold(&display, fg)
            }
        }
    };

    anim::wrap_urgent_blink(&rendered, is_urgent && ctx.can_blink())
}

fn format_context(
    c: &ContextWindow,
    exceeds_200k: bool,
    ctx: &RenderCtx<'_>,
    detail: DetailLevel,
) -> Option<String> {
    let pct = c.used_percentage.or_else(|| {
        let size = c.context_window_size.filter(|&s| s > 0)?;
        let used = c.total_input_tokens.unwrap_or(0) + c.total_output_tokens.unwrap_or(0);
        Some((used as f64 / size as f64) * 100.0)
    })?;

    let clamped = pct.clamp(0.0, 100.0);
    let (fill_color, empty_color) = if clamped >= 80.0 {
        (ctx.palette.danger, ctx.palette.bar_empty_danger)
    } else if clamped >= 60.0 {
        (ctx.palette.warn, ctx.palette.bar_empty_warn)
    } else {
        (ctx.palette.healthy, ctx.palette.bar_empty_healthy)
    };

    let bar = render_bar(clamped, 8, fill_color, empty_color, ctx);
    let warn = if exceeds_200k {
        ctx.paint_bold("!", ctx.palette.danger)
    } else {
        String::new()
    };

    let used_tokens = c.total_input_tokens.unwrap_or(0) + c.total_output_tokens.unwrap_or(0);
    let token_detail = if detail == DetailLevel::Compact {
        String::new()
    } else {
        match (used_tokens > 0, c.context_window_size.filter(|&s| s > 0)) {
            (_, Some(size)) => format!(
                " {}",
                ctx.paint_dim(
                    &format!("({}/{})", format_tokens(used_tokens), format_tokens(size)),
                    ctx.palette.muted
                )
            ),
            (true, None) => format!(
                " {}",
                ctx.paint_dim(
                    &format!("({})", format_tokens(used_tokens)),
                    ctx.palette.muted
                )
            ),
            (false, None) => String::new(),
        }
    };

    let compact_flash = ctx
        .flash
        .compact_delta
        .map(|delta| {
            format!(
                " {}",
                ctx.paint(
                    &format!("↓ -{}", format_tokens(delta.unsigned_abs())),
                    ctx.palette.healthy
                )
            )
        })
        .unwrap_or_default();

    let prefix = if ctx.icons == IconSet::None {
        format!("{} ", ctx.paint_dim("ctx", ctx.palette.muted))
    } else {
        ctx.paint(ctx.icon("ctx"), ctx.palette.muted)
    };

    let seg = if ctx.bar == BarStyle::Line && ctx.style != ChromeStyle::Ascii {
        let pct_painted = ctx.paint(&format!("{clamped:.1}%"), fill_color);
        format!("{prefix}{bar} {pct_painted}{warn}{token_detail}{compact_flash}")
    } else {
        let open = ctx.paint("[", fill_color);
        let close_pct = ctx.paint(&format!("] {clamped:.1}%"), fill_color);
        format!("{prefix}{open}{bar}{close_pct}{warn}{token_detail}{compact_flash}")
    };
    let is_critical = clamped >= 90.0;
    Some(anim::wrap_urgent_blink(
        &seg,
        is_critical && ctx.can_blink(),
    ))
}

fn format_cache_hit(c: &ContextWindow, ctx: &RenderCtx<'_>) -> Option<String> {
    let cur = c.current_usage.as_ref()?;
    let read = cur.cache_read_input_tokens.unwrap_or(0);
    if read == 0 {
        return None;
    }
    let input = cur.input_tokens.unwrap_or(0);
    let creation = cur.cache_creation_input_tokens.unwrap_or(0);
    let denom = input + creation + read;
    if denom == 0 {
        return None;
    }
    let pct = (read as f64 / denom as f64) * 100.0;
    let text = if ctx.icons == IconSet::None {
        format!("cache {pct:.0}%")
    } else {
        format!("{}{pct:.0}%", ctx.icon("cache"))
    };
    Some(ctx.paint(&text, ctx.palette.state_work))
}

fn format_cost(cost: &CostInfo, ctx: &RenderCtx<'_>, detail: DetailLevel) -> Option<String> {
    let total = cost.total_usd?;
    let prefix = if cost.estimated.unwrap_or(false) {
        "~"
    } else {
        ""
    };

    let formatted = format_usd(total);
    let sub = if detail == DetailLevel::Compact {
        String::new()
    } else {
        cost.subagent_usd
            .filter(|&s| s >= 0.005)
            .map(|s| format!(" (+{} sub)", format_usd(s)))
            .unwrap_or_default()
    };

    let mut seg = ctx.paint(&format!("{prefix}{formatted}{sub}"), ctx.palette.cost);
    if let Some(delta) = ctx.flash.cost_delta {
        seg.push(' ');
        seg.push_str(&ctx.paint(&format!("+{}", format_usd(delta)), ctx.palette.healthy));
    }
    Some(seg)
}

fn format_quota(
    quotas: &BTreeMap<String, QuotaBucket>,
    ctx: &RenderCtx<'_>,
    detail: DetailLevel,
) -> Option<String> {
    let best = quotas
        .iter()
        .filter(|(_, q)| !q.disabled.unwrap_or(false))
        .filter_map(|(k, q)| q.remaining_fraction.map(|f| (f, k.as_str(), q)))
        .min_by(|a, b| a.0.total_cmp(&b.0));

    let (frac, key, bucket) = best?;
    let pct = (frac * 100.0).clamp(0.0, 100.0);
    let color = if pct < 20.0 {
        ctx.palette.danger
    } else if pct < 50.0 {
        ctx.palette.warn
    } else {
        ctx.palette.healthy
    };

    let label = if ctx.icons == IconSet::None {
        match (quota_window_label(key), detail) {
            (Some("weekly"), DetailLevel::Compact) => format!("quota wk {pct:.0}%"),
            (Some(window), _) => format!("quota {window} {pct:.0}%"),
            (None, _) => format!("quota {pct:.0}%"),
        }
    } else {
        let icon = ctx.icon("quota");
        match quota_window_label(key) {
            Some("weekly") => format!("{icon}wk {pct:.0}%"),
            Some(window) => format!("{icon}{window} {pct:.0}%"),
            None => format!("{icon}{pct:.0}%"),
        }
    };

    let reset = if detail == DetailLevel::Compact {
        String::new()
    } else {
        bucket
            .reset_in_seconds
            .filter(|&s| s > 0)
            .map(|s| {
                format!(
                    " {}",
                    ctx.paint_dim(&format!("({})", format_duration(s)), ctx.palette.muted)
                )
            })
            .unwrap_or_default()
    };

    let seg = format!("{}{reset}", ctx.paint(&label, color));
    let is_critical = pct < 10.0;
    Some(anim::wrap_urgent_blink(
        &seg,
        is_critical && ctx.can_blink(),
    ))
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
    fill_color: Color,
    empty_color: Color,
    ctx: &RenderCtx<'_>,
) -> String {
    if ctx.bar == BarStyle::Smooth {
        return render_smooth_bar(pct, width, fill_color, empty_color, ctx);
    }

    let filled = ((pct / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    let empty = width - filled;

    let (fill_glyph, empty_glyph, track_color) = match ctx.bar {
        BarStyle::Line => {
            if ctx.style == ChromeStyle::Ascii {
                ("=", "-", ctx.palette.divider)
            } else {
                ("━", "─", ctx.palette.divider)
            }
        }
        BarStyle::Parallelogram => ("▰", "▱", empty_color),
        BarStyle::Dots => ("●", "○", empty_color),
        BarStyle::Blocks | BarStyle::Smooth => {
            if ctx.style == ChromeStyle::Ascii {
                ("#", "-", empty_color)
            } else if !ctx.use_color {
                ("█", "░", empty_color)
            } else {
                (BAR_SEGMENT, BAR_SEGMENT, empty_color)
            }
        }
    };

    if !ctx.use_color {
        return format!("{}{}", fill_glyph.repeat(filled), empty_glyph.repeat(empty));
    }

    let mut out = String::new();
    if filled > 0 {
        if ctx.can_shimmer() {
            if let (Some(base_rgb), Some(hi_rgb)) =
                (fill_color.rgb(), ctx.palette.text_primary.rgb())
            {
                if filled > 1 {
                    out.push_str(&fill_color.fg());
                    out.push_str(&fill_glyph.repeat(filled - 1));
                    out.push_str(RESET);
                }
                let pulse = anim::pulse_rgb(base_rgb, hi_rgb, ctx.tick);
                out.push_str(&Color::Rgb(pulse.0, pulse.1, pulse.2).fg());
                out.push_str(fill_glyph);
                out.push_str(RESET);
            } else {
                out.push_str(&fill_color.fg());
                out.push_str(&fill_glyph.repeat(filled));
                out.push_str(RESET);
            }
        } else {
            out.push_str(&fill_color.fg());
            out.push_str(&fill_glyph.repeat(filled));
            out.push_str(RESET);
        }
    }
    if empty > 0 {
        out.push_str(&track_color.fg());
        out.push_str(&empty_glyph.repeat(empty));
        out.push_str(RESET);
    }
    out
}

fn render_smooth_bar(
    pct: f64,
    width: usize,
    fill_color: Color,
    empty_color: Color,
    ctx: &RenderCtx<'_>,
) -> String {
    let total_steps = width * 8;
    let filled_steps = ((pct.clamp(0.0, 100.0) / 100.0) * total_steps as f64).round() as usize;
    let filled_steps = filled_steps.min(total_steps);

    let full_cells = filled_steps / 8;
    let rem = filled_steps % 8;
    let empty_cells = width - full_cells - usize::from(rem > 0);

    let mut out = String::new();
    if !ctx.use_color {
        out.push_str(&"█".repeat(full_cells));
        if rem > 0 {
            out.push(SMOOTH_BLOCKS[rem - 1]);
        }
        out.push_str(&"░".repeat(empty_cells));
        return out;
    }

    if full_cells > 0 {
        if ctx.can_shimmer() && rem == 0 {
            if let (Some(base_rgb), Some(hi_rgb)) =
                (fill_color.rgb(), ctx.palette.text_primary.rgb())
            {
                if full_cells > 1 {
                    out.push_str(&fill_color.fg());
                    out.push_str(&"█".repeat(full_cells - 1));
                    out.push_str(RESET);
                }
                let pulse = anim::pulse_rgb(base_rgb, hi_rgb, ctx.tick);
                out.push_str(&Color::Rgb(pulse.0, pulse.1, pulse.2).fg());
                out.push('█');
                out.push_str(RESET);
            } else {
                out.push_str(&fill_color.fg());
                out.push_str(&"█".repeat(full_cells));
                out.push_str(RESET);
            }
        } else {
            out.push_str(&fill_color.fg());
            out.push_str(&"█".repeat(full_cells));
            out.push_str(RESET);
        }
    }

    if rem > 0 {
        let fg = if ctx.can_shimmer() {
            if let (Some(base_rgb), Some(hi_rgb)) =
                (fill_color.rgb(), ctx.palette.text_primary.rgb())
            {
                let pulse = anim::pulse_rgb(base_rgb, hi_rgb, ctx.tick);
                Color::Rgb(pulse.0, pulse.1, pulse.2).fg()
            } else {
                fill_color.fg()
            }
        } else {
            fill_color.fg()
        };
        out.push_str(&empty_color.bg());
        out.push_str(&fg);
        out.push(SMOOTH_BLOCKS[rem - 1]);
        out.push_str(RESET);
    }

    if empty_cells > 0 {
        out.push_str(&empty_color.fg());
        out.push_str(&"█".repeat(empty_cells));
        out.push_str(RESET);
    }

    out
}

pub fn format_tokens(n: u64) -> String {
    if n >= 999_500 {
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
/// If the first segment alone exceeds `max_width`, it is truncated with `…` (and reset if ANSI was used).
fn join_fitting(segments: &[String], max_width: usize, sep: &str) -> String {
    let sep_width = visible_width(sep);
    let mut out = String::new();
    let mut current_width = 0usize;

    for (idx, seg) in segments.iter().enumerate() {
        let seg_width = visible_width(seg);
        if idx == 0 {
            if seg_width > max_width {
                return truncate_visible(seg, max_width);
            }
            out.push_str(seg);
            current_width = seg_width;
            continue;
        }

        let needed = sep_width + seg_width;
        if current_width + needed > max_width {
            continue;
        }

        out.push_str(sep);
        out.push_str(seg);
        current_width += needed;
    }

    out
}

/// Truncates `s` to at most `max_width` visible terminal columns, appending `…` when truncated.
/// Preserves ANSI CSI/OSC escape sequences encountered before the cut point and appends RESET
/// if any ANSI escape sequences were present.
fn truncate_visible(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if visible_width(s) <= max_width {
        return s.to_string();
    }

    let budget = max_width - 1;
    let has_ansi = s.contains('\x1b');
    let mut out = String::new();
    let mut width = 0usize;
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            out.push(c);
            match chars.peek().copied() {
                Some('[') => {
                    out.push(chars.next().unwrap());
                    for next in chars.by_ref() {
                        out.push(next);
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    out.push(chars.next().unwrap());
                    while let Some(next) = chars.next() {
                        out.push(next);
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            out.push(chars.next().unwrap());
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }

        let cw = char_width(c);
        if cw > 0 && width + cw > budget {
            break;
        }
        out.push(c);
        width += cw;
    }

    out.push('…');
    if has_ansi {
        out.push_str(RESET);
    }
    out
}

/// Strips ANSI CSI and OSC escape sequences from `s`.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                    continue;
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

/// Computes visible terminal column width by ignoring ANSI CSI/OSC escape sequences
/// and accounting for zero-width code points, East Asian Wide / Emoji (2 columns),
/// and Nerd Font Private Use Area glyphs (1 column).
pub fn visible_width(s: &str) -> usize {
    let mut width = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                // CSI sequence: ESC [ ... <final byte 0x40..=0x7E>
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                    continue;
                }
                // OSC sequence: ESC ] ... (BEL | ST)
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }
        width += char_width(c);
    }
    width
}

fn char_width(c: char) -> usize {
    let u = c as u32;

    if c.is_control() {
        return 0;
    }

    // Zero-width code points: combining marks, variation selectors, ZWJ/format chars, skin tones.
    if matches!(
        u,
        0x00AD
            | 0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFEFF
            | 0x1F3FB..=0x1F3FF
            | 0xE0100..=0xE01EF
    ) {
        return 0;
    }

    // Nerd Font Private Use Area glyphs occupy 1 column.
    if matches!(u, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD) {
        return 1;
    }

    // East Asian Wide / Fullwidth and Emoji ranges (2 columns).
    if matches!(
        u,
        0x1100..=0x115F
            | 0x231A..=0x231B
            | 0x2329..=0x232A
            | 0x23E9..=0x23EC
            | 0x23F0
            | 0x23F3
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F200..=0x1F202
            | 0x1F21A
            | 0x1F22F
            | 0x1F232..=0x1F236
            | 0x1F238..=0x1F23A
            | 0x1F250..=0x1F251
            | 0x1F300..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F900..=0x1F9FF
            | 0x1FA70..=0x1FAFF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    ) {
        return 2;
    }

    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::{CurrentUsage, ModelInfo, SubagentInfo, WorkspaceInfo};
    use std::collections::BTreeSet;

    fn sample_payload() -> StatusPayload {
        let raw = include_str!("../testdata/sample.json");
        serde_json::from_str(raw).expect("valid sample json")
    }

    fn has_pua(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD
            )
        })
    }

    #[test]
    fn renders_empty_payload_gracefully() {
        let payload = StatusPayload::default();
        let output = render_with_color(&payload, true);
        assert!(output.contains("AGY"));
    }

    #[test]
    fn renders_full_sample_payload() {
        let payload = sample_payload();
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
    fn default_antigravity_matches_render_with_color_byte_for_byte() {
        let payload = sample_payload();
        let a = render_with_color(&payload, true);
        let b = render_with_config(
            &payload,
            &ToolbarConfig::default(),
            0,
            &DeltaFlash::default(),
        );
        assert_eq!(a, b);
    }

    #[test]
    fn no_color_strips_all_ansi_across_all_themes() {
        let payload = sample_payload();
        for theme_name in theme::THEME_NAMES {
            let cfg = ToolbarConfig {
                theme: (*theme_name).to_string(),
                anim: "full".to_string(),
                no_color: true,
                ..ToolbarConfig::default()
            };
            let out = render_with_config(&payload, &cfg, 3, &DeltaFlash::default());
            assert!(
                !out.contains('\x1b'),
                "theme {theme_name} leaked ANSI when no_color=true: {out:?}"
            );
        }
    }

    #[test]
    fn ansi16_emits_no_truecolor_sequences() {
        let mut payload = sample_payload();
        payload.agent_state = Some("working".into());
        let cfg = ToolbarConfig {
            theme: "ansi16".to_string(),
            anim: "full".to_string(),
            style: "capsules".to_string(),
            bar: "smooth".to_string(),
            ..ToolbarConfig::default()
        };
        let out = render_with_config(&payload, &cfg, 2, &DeltaFlash::default());
        assert!(!out.contains("38;2;"), "ansi16 leaked 24-bit fg: {out:?}");
        assert!(!out.contains("48;2;"), "ansi16 leaked 24-bit bg: {out:?}");
    }

    #[test]
    fn chameleon_switches_across_model_families() {
        let mut p_neon = sample_payload();
        p_neon.model = Some(ModelInfo {
            id: Some("gemini-neon".into()),
            display_name: Some("Neon".into()),
            ..Default::default()
        });
        let mut p_carbon = sample_payload();
        p_carbon.model = Some(ModelInfo {
            id: Some("gemini-carbon".into()),
            display_name: Some("Carbon".into()),
            ..Default::default()
        });
        let cfg = ToolbarConfig {
            theme: "chameleon".into(),
            ..ToolbarConfig::default()
        };
        let out_neon = render_with_config(&p_neon, &cfg, 0, &DeltaFlash::default());
        let out_carbon = render_with_config(&p_carbon, &cfg, 0, &DeltaFlash::default());
        assert_ne!(out_neon, out_carbon);
    }

    #[test]
    fn formats_quota_window_for_weekly_and_five_hour_buckets() {
        let palette = theme::resolve("antigravity", "", "", &BTreeMap::new(), true);
        let flash = DeltaFlash::default();
        let ctx = RenderCtx {
            palette: &palette,
            use_color: false,
            style: ChromeStyle::Minimal,
            layout: LayoutMode::Left,
            bar: BarStyle::Blocks,
            icons: IconSet::None,
            anim_mode: AnimMode::Off,
            spinner: SpinnerStyle::Braille,
            urgent_blink: false,
            tick: 0,
            flash: &flash,
        };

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

        let five_hour = format_quota(&quotas, &ctx, DetailLevel::Full).expect("quota segment");
        assert_eq!(five_hour, "quota 5h 42% (3h12m)");

        quotas.get_mut("gemini-5h").unwrap().remaining_fraction = Some(0.95);
        let weekly = format_quota(&quotas, &ctx, DetailLevel::Full).expect("quota segment");
        assert_eq!(weekly, "quota weekly 85% (6d11h)");
        let weekly_compact =
            format_quota(&quotas, &ctx, DetailLevel::Compact).expect("compact quota segment");
        assert_eq!(weekly_compact, "quota wk 85%");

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

        // Default `line` bar uses palette.divider (71, 85, 105 in antigravity) for 1px recessed `─` track and omits brackets.
        let colored = render_with_config_and_caps(
            &payload,
            &ToolbarConfig::default(),
            0,
            &DeltaFlash::default(),
            Some("xterm-256color"),
            true,
        );
        assert!(colored.contains("\x1b[38;2;71;85;105m"));
        assert!(colored.contains("────────"));
        assert!(colored.contains("0.0%"));
        assert!(colored.contains("(0/1.0M)"));

        // Without truecolor capability, default `auto` theme falls back to `ansi16` (no 24-bit RGB sequences).
        let fallback_16 = render_with_config_and_caps(
            &payload,
            &ToolbarConfig::default(),
            0,
            &DeltaFlash::default(),
            Some("xterm"),
            false,
        );
        assert!(!fallback_16.contains("38;2;"));
        assert!(!fallback_16.contains("48;2;"));
        assert!(fallback_16.contains("────────"));

        let plain = render_with_color(&payload, false);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("──────── 0.0% (0/1.0M)"));

        // `blocks` bar preserves `[░░░░░░░░]` / `bar_empty_healthy` (36, 66, 59) recessed slots.
        let blocks_colored = render_with_config_and_caps(
            &payload,
            &ToolbarConfig {
                bar: "blocks".into(),
                ..ToolbarConfig::default()
            },
            0,
            &DeltaFlash::default(),
            Some("xterm-256color"),
            true,
        );
        assert!(blocks_colored.contains("\x1b[38;2;36;66;59m"));
        assert!(blocks_colored.contains("0.0%"));
        assert!(blocks_colored.contains("(0/1.0M)"));

        let blocks_plain = render_with_config(
            &payload,
            &ToolbarConfig {
                bar: "blocks".into(),
                no_color: true,
                ..ToolbarConfig::default()
            },
            0,
            &DeltaFlash::default(),
        );
        assert!(!blocks_plain.contains('\x1b'));
        assert!(blocks_plain.contains("[░░░░░░░░] 0.0% (0/1.0M)"));
    }

    #[test]
    fn smooth_bar_produces_64_distinct_steps_with_exact_width() {
        let palette = theme::resolve("antigravity", "", "", &BTreeMap::new(), true);
        let flash = DeltaFlash::default();
        let ctx = RenderCtx {
            palette: &palette,
            use_color: true,
            style: ChromeStyle::Minimal,
            layout: LayoutMode::Left,
            bar: BarStyle::Smooth,
            icons: IconSet::None,
            anim_mode: AnimMode::Off,
            spinner: SpinnerStyle::Braille,
            urgent_blink: false,
            tick: 0,
            flash: &flash,
        };

        let mut seen = BTreeSet::new();
        for step in 0..=64 {
            let pct = (step as f64 / 64.0) * 100.0;
            let bar = render_bar(pct, 8, palette.healthy, palette.bar_empty_healthy, &ctx);
            assert_eq!(visible_width(&bar), 8, "step {step} bar had wrong width");
            seen.insert(bar);
        }
        assert_eq!(seen.len(), 65, "expected 65 unique states (0..=64)");
    }

    #[test]
    fn all_style_bar_icon_combos_fit_terminal_width_and_respect_no_pua() {
        let mut payload = sample_payload();
        payload.terminal_width = Some(55);

        for style in ["minimal", "capsules", "ascii", "compact"] {
            for bar in ["line", "blocks", "smooth", "parallelogram", "dots"] {
                for icons in ["none", "unicode", "nerd"] {
                    let cfg = ToolbarConfig {
                        style: style.into(),
                        bar: bar.into(),
                        icons: icons.into(),
                        ..ToolbarConfig::default()
                    };
                    let out = render_with_config(&payload, &cfg, 0, &DeltaFlash::default());
                    for line in out.lines() {
                        assert!(
                            visible_width(line) <= 55,
                            "combo ({style}, {bar}, {icons}) exceeded 55 ({}): {line}",
                            visible_width(line)
                        );
                    }
                    if icons != "nerd" {
                        assert!(
                            !has_pua(&out),
                            "combo ({style}, {bar}, {icons}) emitted PUA char"
                        );
                        assert!(
                            !out.contains('\u{26a1}') && !out.contains('\u{2387}'),
                            "combo ({style}, {bar}, {icons}) emitted banned glyph: {out:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn icon_modes_drop_boilerplate_words_and_apply_typographic_hierarchy() {
        let tmp_root =
            env::temp_dir().join(format!("agy-toolbar-render-icons-{}", std::process::id()));
        let repo_dir = tmp_root.join("agy-toolbar");
        std::fs::create_dir_all(repo_dir.join(".git")).unwrap();
        std::fs::write(
            repo_dir.join(".git/HEAD"),
            "ref: refs/heads/feat/ui-polish\n",
        )
        .unwrap();

        let mut payload = sample_payload();
        payload.workspace = Some(WorkspaceInfo {
            current_dir: Some(repo_dir.to_string_lossy().into_owned()),
            project_dir: Some(repo_dir.to_string_lossy().into_owned()),
        });
        payload.exceeds_200k_tokens = Some(true);
        payload.pending_input_count = Some(1);
        payload.terminal_width = Some(140);

        let unicode_colored = render_with_config(
            &payload,
            &ToolbarConfig {
                icons: "unicode".into(),
                ..ToolbarConfig::default()
            },
            0,
            &DeltaFlash::default(),
        );
        assert!(unicode_colored.contains("\x1b[1m"), "missing SGR bold");
        assert!(unicode_colored.contains("\x1b[2m"), "missing SGR dim");

        let unicode_plain = strip_ansi(&unicode_colored);
        assert!(unicode_plain.contains("● READY"));
        assert!(unicode_plain.contains("◧ ━─────── 14.2%! (149k/1.0M)"));
        assert!(unicode_plain.contains("↯ 25%"));
        assert!(unicode_plain.contains("◕ wk 94% (6d11h)"));
        assert!(unicode_plain.contains("agy-toolbar › feat/ui-polish"));
        assert!(unicode_plain.contains("◈ 1/2 agents · ▪ 1 task · ▫ 2 artifacts · » 1 queued"));
        assert!(!unicode_plain.contains("ctx"));
        assert!(!unicode_plain.contains("cache"));
        assert!(!unicode_plain.contains("quota"));
        assert!(!unicode_plain.contains("(feat/ui-polish)"));

        let nerd_colored = render_with_config(
            &payload,
            &ToolbarConfig {
                icons: "nerd".into(),
                style: "capsules".into(),
                ..ToolbarConfig::default()
            },
            0,
            &DeltaFlash::default(),
        );
        assert!(
            nerd_colored.contains("\x1b[1m"),
            "missing SGR bold in nerd capsules"
        );
        assert!(
            nerd_colored.contains("\x1b[2m"),
            "missing SGR dim in nerd capsules"
        );

        let nerd_plain = strip_ansi(&nerd_colored);
        assert!(nerd_plain.contains("\u{f00c} READY"));
        assert!(nerd_plain.contains("\u{f2db} ━─────── 14.2%! (149k/1.0M)"));
        assert!(nerd_plain.contains("\u{f0e7} 25%"));
        assert!(nerd_plain.contains("\u{f200} wk 94% (6d11h)"));
        assert!(nerd_plain.contains("\u{f07b} agy-toolbar  \u{e725} feat/ui-polish"));
        assert!(nerd_plain.contains("\u{f14e} PLAN"));
        assert!(nerd_plain.contains("\u{f0c0} 1/2 · \u{f0ae} 1 · \u{f15c} 2 · \u{f01c} 1"));
        assert!(!nerd_plain.contains("ctx"));
        assert!(!nerd_plain.contains("cache"));
        assert!(!nerd_plain.contains("quota"));
        assert!(!nerd_plain.contains("agents"));
        assert!(!nerd_plain.contains("task"));
        assert!(!nerd_plain.contains("artifacts"));
        assert!(!nerd_plain.contains("queued"));

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn respects_narrow_terminal_width() {
        let mut payload = sample_payload();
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
        assert_eq!(format_tokens(999_499), "999k");
        assert_eq!(format_tokens(999_500), "1.0M");
        assert_eq!(format_tokens(999_600), "1.0M");
        assert_eq!(format_tokens(1_048_576), "1.0M");

        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.0042), "$0.0042");
        assert_eq!(format_usd(0.4213), "$0.42");

        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(900), "15m");
        assert_eq!(format_duration(11_520), "3h12m");
        assert_eq!(format_duration(560_580), "6d11h");
    }

    #[test]
    fn visible_width_handles_ansi_csi_and_osc() {
        assert_eq!(visible_width("\x1b[38;2;52;211;153mREADY\x1b[0m"), 5);
        assert_eq!(
            visible_width("\x1b]8;;https://example.com\x07click\x1b]8;;\x07"),
            5
        );
        assert_eq!(
            visible_width("\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\"),
            4
        );
    }

    #[test]
    fn visible_width_handles_wide_zero_width_and_nerd_font_pua() {
        assert_eq!(visible_width("中文"), 4);
        assert_eq!(visible_width("a中b"), 4);
        assert_eq!(visible_width("🚀"), 2);
        assert_eq!(visible_width("❤\u{fe0f}"), 1);
        assert_eq!(visible_width("⚡"), 2);
        assert_eq!(visible_width("⚡\u{fe0f}"), 2);
        assert_eq!(visible_width("e\u{0301}"), 1);
        assert_eq!(visible_width("a\u{200d}b"), 2);
        assert_eq!(visible_width("\u{e0b0}"), 1);
        assert_eq!(visible_width("\u{f0001}"), 1);
        assert_eq!(visible_width("\u{100001}"), 1);
    }

    #[test]
    fn join_fitting_truncates_oversized_first_segment() {
        let seg_plain = vec!["very-long-workspace-directory-name (feature/branch)".to_string()];
        let truncated_plain = join_fitting(&seg_plain, 25, " │ ");
        assert_eq!(visible_width(&truncated_plain), 25);
        assert!(truncated_plain.ends_with('…'));
        assert!(!truncated_plain.contains('\x1b'));

        let seg_colored = vec![format!(
            "\x1b[38;2;56;189;248mvery-long-workspace-directory-name{RESET} \x1b[38;2;52;211;153m(feature/branch){RESET}"
        )];
        let truncated_colored = join_fitting(&seg_colored, 25, " │ ");
        assert_eq!(visible_width(&truncated_colored), 25);
        assert!(truncated_colored.contains('…'));
        assert!(truncated_colored.ends_with(RESET));

        let payload = StatusPayload {
            workspace: Some(WorkspaceInfo {
                current_dir: Some(
                    "/home/user/extremely-long-repository-name-exceeding-width".into(),
                ),
                ..Default::default()
            }),
            agent_state: Some("idle".into()),
            terminal_width: Some(25),
            ..Default::default()
        };
        let output = render_with_color(&payload, true);
        for line in output.lines() {
            assert!(
                visible_width(line) <= 25,
                "line exceeded width 25 ({}): {line}",
                visible_width(line)
            );
        }
    }

    #[test]
    fn format_cache_hit_includes_cache_creation_tokens() {
        let palette = theme::resolve("antigravity", "", "", &BTreeMap::new(), true);
        let flash = DeltaFlash::default();
        let ctx = RenderCtx {
            palette: &palette,
            use_color: false,
            style: ChromeStyle::Minimal,
            layout: LayoutMode::Left,
            bar: BarStyle::Blocks,
            icons: IconSet::None,
            anim_mode: AnimMode::Off,
            spinner: SpinnerStyle::Braille,
            urgent_blink: false,
            tick: 0,
            flash: &flash,
        };
        let cw = ContextWindow {
            current_usage: Some(CurrentUsage {
                input_tokens: Some(100),
                cache_creation_input_tokens: Some(200),
                cache_read_input_tokens: Some(100),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(format_cache_hit(&cw, &ctx), Some("cache 25%".into()));
    }

    #[test]
    fn animation_ticks_advance_spinner_and_equalizer_with_constant_width() {
        let mut payload = sample_payload();
        payload.agent_state = Some("working".into());
        payload.subagents = Some(vec![SubagentInfo {
            status: Some("running".into()),
            ..Default::default()
        }]);
        let cfg = ToolbarConfig {
            anim: "subtle".into(),
            ..ToolbarConfig::default()
        };

        let out0 = render_with_config_and_term(
            &payload,
            &cfg,
            0,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        let out1 = render_with_config_and_term(
            &payload,
            &cfg,
            1,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        assert_ne!(out0, out1);
        for (l0, l1) in out0.lines().zip(out1.lines()) {
            assert_eq!(visible_width(l0), visible_width(l1));
        }

        // TERM=dumb disables animation cleanly.
        let dumb0 =
            render_with_config_and_term(&payload, &cfg, 0, &DeltaFlash::default(), Some("dumb"));
        let dumb1 =
            render_with_config_and_term(&payload, &cfg, 1, &DeltaFlash::default(), Some("dumb"));
        assert_eq!(dumb0, dumb1);

        // Idle state stays static across ticks.
        payload.agent_state = Some("idle".into());
        payload.subagents = None;
        let idle0 = render_with_config_and_term(
            &payload,
            &cfg,
            0,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        let idle1 = render_with_config_and_term(
            &payload,
            &cfg,
            1,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        assert_eq!(idle0, idle1);
    }

    #[test]
    fn full_shimmer_preserves_width_and_urgent_blink_only_on_urgent_states() {
        let mut payload = sample_payload();
        payload.agent_state = Some("working".into());
        let cfg = ToolbarConfig {
            anim: "full".into(),
            urgent_blink: true,
            ..ToolbarConfig::default()
        };
        let cfg_subtle = ToolbarConfig {
            anim: "subtle".into(),
            urgent_blink: true,
            ..ToolbarConfig::default()
        };

        let shimmer = render_with_config_and_term(
            &payload,
            &cfg,
            2,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        let subtle_out = render_with_config_and_term(
            &payload,
            &cfg_subtle,
            2,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        assert_eq!(
            visible_width(shimmer.lines().next().unwrap()),
            visible_width(subtle_out.lines().next().unwrap())
        );
        assert!(!shimmer.contains("\x1b[5m"));

        payload.agent_state = Some("error".into());
        let err_out = render_with_config_and_term(
            &payload,
            &cfg,
            2,
            &DeltaFlash::default(),
            Some("xterm-256color"),
        );
        assert!(err_out.contains("\x1b[5m"));
    }

    #[test]
    fn delta_flash_badges_render_correctly() {
        let mut payload = sample_payload();
        payload.terminal_width = Some(140);
        let flash = DeltaFlash {
            compact_delta: Some(-42_000),
            turn_duration_ms: Some(3_400),
            cost_delta: Some(0.05),
            subagent_completed: true,
        };
        let cfg = ToolbarConfig {
            no_color: true,
            ..ToolbarConfig::default()
        };
        let out = render_with_config(&payload, &cfg, 0, &flash);
        assert!(out.contains("✓ READY (3.4s)"));
        assert!(out.contains("↓ -42k"));
        assert!(out.contains("+$0.05"));
        assert!(out.contains("1/2 agents ✓"));
    }

    #[test]
    fn custom_line_layouts_render_effort_plan_tier_and_title() {
        let mut payload = sample_payload();
        payload.model = Some(ModelInfo {
            id: Some("gemini-neon".into()),
            display_name: Some("Neon".into()),
            effort: Some("high".into()),
        });
        let cfg = ToolbarConfig {
            no_color: true,
            line1: Some(vec![
                "state".into(),
                "model".into(),
                "effort".into(),
                "plan_tier".into(),
            ]),
            line2: Some(vec!["title".into()]),
            ..ToolbarConfig::default()
        };
        let out = render_with_config(&payload, &cfg, 0, &DeltaFlash::default());
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("READY"));
        assert!(lines[0].contains("Neon"));
        assert!(lines[0].contains("high"));
        assert!(lines[0].contains("Pro"));
        assert_eq!(lines[1], "Build custom Rust status bar");
    }

    #[test]
    fn progressive_compaction_retains_trailing_segments_before_dropping() {
        let tmp_root =
            env::temp_dir().join(format!("agy-toolbar-compact-width-{}", std::process::id()));
        let repo_dir = tmp_root.join("agy-toolbar");
        std::fs::create_dir_all(repo_dir.join(".git")).unwrap();
        std::fs::write(
            repo_dir.join(".git/HEAD"),
            "ref: refs/heads/feat/very-long-responsive-layout-branch\n",
        )
        .unwrap();

        let mut payload = sample_payload();
        payload.workspace = Some(WorkspaceInfo {
            current_dir: Some(repo_dir.to_string_lossy().into_owned()),
            project_dir: Some(repo_dir.to_string_lossy().into_owned()),
        });
        // At 78 cols, full segments would overflow (> 95 cols) and drop cache & activity,
        // whereas progressive compaction strips parentheticals and keeps all segments visible.
        payload.terminal_width = Some(78);

        let cfg = ToolbarConfig {
            icons: "unicode".into(),
            no_color: true,
            ..ToolbarConfig::default()
        };
        let out = render_with_config(&payload, &cfg, 0, &DeltaFlash::default());
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        for line in &lines {
            assert!(
                visible_width(line) <= 78,
                "exceeded 78 cols ({}): {line}",
                visible_width(line)
            );
        }
        // Line 1 compacted `(149k/1.0M)` and `(+$0.09 sub)` so both `$0.42` and `↯ 25%` still fit!
        assert!(lines[0].contains("$0.42"), "missing cost: {}", lines[0]);
        assert!(lines[0].contains("↯ 25%"), "missing cache: {}", lines[0]);
        assert!(!lines[0].contains("(149k/1.0M)"));
        assert!(!lines[0].contains("+$0.09 sub"));

        // Line 2 truncated branch, dropped `(6d11h)`, and compacted activity words so quota + activity fit!
        assert!(
            lines[1].contains("feat/very-long-resp…"),
            "expected truncated branch: {}",
            lines[1]
        );
        assert!(lines[1].contains("◕ wk 94%"), "missing quota: {}", lines[1]);
        assert!(
            lines[1].contains("◈ 1/2 · ▪ 1 · ▫ 2"),
            "missing compacted activity: {}",
            lines[1]
        );

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn split_layout_right_aligns_secondary_telemetry_and_renders_worktree_badge() {
        let tmp_root = env::temp_dir().join(format!("agy-toolbar-split-wt-{}", std::process::id()));
        let wt_dir = tmp_root.join("agy-toolbar-wt");
        let real_git = tmp_root.join("main/.git/worktrees/agy-toolbar-wt");
        std::fs::create_dir_all(&wt_dir).unwrap();
        std::fs::create_dir_all(&real_git).unwrap();
        std::fs::write(
            wt_dir.join(".git"),
            format!("gitdir: {}\n", real_git.display()),
        )
        .unwrap();
        std::fs::write(real_git.join("HEAD"), "ref: refs/heads/feat/wt-test\n").unwrap();

        let mut payload = sample_payload();
        payload.workspace = Some(WorkspaceInfo {
            current_dir: Some(wt_dir.to_string_lossy().into_owned()),
            project_dir: Some(wt_dir.to_string_lossy().into_owned()),
        });
        payload.terminal_width = Some(110);

        let cfg = ToolbarConfig {
            layout: "split".into(),
            icons: "unicode".into(),
            no_color: true,
            ..ToolbarConfig::default()
        };
        let out = render_with_config(&payload, &cfg, 0, &DeltaFlash::default());
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            visible_width(lines[0]),
            110,
            "line 1 not right-aligned: {}",
            lines[0]
        );
        assert_eq!(
            visible_width(lines[1]),
            110,
            "line 2 not right-aligned: {}",
            lines[1]
        );
        assert!(lines[0].ends_with("↯ 25%"));
        assert!(lines[1].contains("agy-toolbar-wt › feat/wt-test ⇄ wt"));
        assert!(lines[1].ends_with("▫ 2 artifacts"));

        // Narrow terminal gracefully falls back without overflowing terminal_width.
        payload.terminal_width = Some(52);
        let narrow = render_with_config(&payload, &cfg, 0, &DeltaFlash::default());
        for line in narrow.lines() {
            assert!(
                visible_width(line) <= 52,
                "split narrow line overflowed 52 ({}): {line}",
                visible_width(line)
            );
        }

        let _ = std::fs::remove_dir_all(&tmp_root);
    }
}
