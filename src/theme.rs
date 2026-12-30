use std::collections::BTreeMap;
use std::env;

/// All built-in theme preset names, including the model-reactive `chameleon` theme.
pub const THEME_NAMES: &[&str] = &[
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
    "chameleon",
];

/// Terminal color value supporting 24-bit RGB, standard 16-color ANSI, or terminal default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Rgb(u8, u8, u8),
    Ansi16(u8),
    #[allow(dead_code)]
    Default,
}

impl Color {
    /// Returns the ANSI SGR foreground escape sequence for this color.
    pub fn fg(&self) -> String {
        match *self {
            Color::Rgb(r, g, b) => format!("\x1b[38;2;{r};{g};{b}m"),
            Color::Ansi16(n) => match n {
                0..=7 => format!("\x1b[{}m", 30 + n),
                8..=15 => format!("\x1b[{}m", 90 + (n - 8)),
                _ => String::new(),
            },
            Color::Default => String::new(),
        }
    }

    /// Returns the ANSI SGR background escape sequence for this color.
    pub fn bg(&self) -> String {
        match *self {
            Color::Rgb(r, g, b) => format!("\x1b[48;2;{r};{g};{b}m"),
            Color::Ansi16(n) => match n {
                0..=7 => format!("\x1b[{}m", 40 + n),
                8..=15 => format!("\x1b[{}m", 100 + (n - 8)),
                _ => String::new(),
            },
            Color::Default => String::new(),
        }
    }

    /// Returns the `(r, g, b)` tuple for `Color::Rgb`, or `None` otherwise.
    pub fn rgb(&self) -> Option<(u8, u8, u8)> {
        match *self {
            Color::Rgb(r, g, b) => Some((r, g, b)),
            Color::Ansi16(_) | Color::Default => None,
        }
    }

    /// Parses `#RRGGBB` or `RRGGBB` hex strings into `Color::Rgb`.
    pub fn from_hex(s: &str) -> Option<Self> {
        let hex = s.trim();
        let hex = hex.strip_prefix('#').unwrap_or(hex);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Color::Rgb(r, g, b))
    }
}

/// Complete semantic color palette for rendering the status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub name: &'static str,
    pub is_ansi16: bool,

    pub text_primary: Color,
    pub text_secondary: Color,
    pub muted: Color,
    pub divider: Color,
    pub dot: Color,

    pub state_ready: Color,
    pub state_work: Color,
    pub state_tool: Color,
    pub state_ask: Color,
    pub state_review: Color,
    pub state_auth: Color,
    pub state_err: Color,

    pub workspace: Color,
    pub branch: Color,
    pub cost: Color,

    pub healthy: Color,
    pub warn: Color,
    pub danger: Color,

    pub bar_empty_healthy: Color,
    pub bar_empty_warn: Color,
    pub bar_empty_danger: Color,

    pub pill_ready_fg: Color,
    pub pill_ready_bg: Color,
    pub pill_work_fg: Color,
    pub pill_work_bg: Color,
    pub pill_tool_fg: Color,
    pub pill_tool_bg: Color,
    pub pill_ask_fg: Color,
    pub pill_ask_bg: Color,
    pub pill_review_fg: Color,
    pub pill_review_bg: Color,
    pub pill_auth_fg: Color,
    pub pill_auth_bg: Color,
    pub pill_err_fg: Color,
    pub pill_err_bg: Color,
    pub pill_mode_fg: Color,
    pub pill_mode_bg: Color,
}

/// All semantic palette color tokens accepted by `colors.<token>` overrides.
pub const COLOR_TOKENS: &[&str] = &[
    "text_primary",
    "text_secondary",
    "muted",
    "divider",
    "dot",
    "state_ready",
    "state_work",
    "state_tool",
    "state_ask",
    "state_review",
    "state_auth",
    "state_err",
    "workspace",
    "branch",
    "cost",
    "healthy",
    "warn",
    "danger",
    "bar_empty_healthy",
    "bar_empty_warn",
    "bar_empty_danger",
    "pill_ready_fg",
    "pill_ready_bg",
    "pill_work_fg",
    "pill_work_bg",
    "pill_tool_fg",
    "pill_tool_bg",
    "pill_ask_fg",
    "pill_ask_bg",
    "pill_review_fg",
    "pill_review_bg",
    "pill_auth_fg",
    "pill_auth_bg",
    "pill_err_fg",
    "pill_err_bg",
    "pill_mode_fg",
    "pill_mode_bg",
];

/// Returns `true` if `name` is `"auto"` or a known built-in theme name (case-insensitive).
pub fn is_valid_theme(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower == "auto" || THEME_NAMES.contains(&lower.as_str())
}

/// Normalizes a color token name (`-` -> `_`, trimmed, lowercase) and checks if it exists on `Palette`.
pub fn normalize_color_token(key: &str) -> Option<String> {
    let normalized = key.trim().to_ascii_lowercase().replace('-', "_");
    COLOR_TOKENS
        .contains(&normalized.as_str())
        .then_some(normalized)
}

impl Palette {
    /// Applies a single semantic token override. Returns `false` if `key` is unknown.
    pub fn apply_override(&mut self, key: &str, color: Color) -> bool {
        let normalized = key.trim().to_ascii_lowercase().replace('-', "_");
        match normalized.as_str() {
            "text_primary" => self.text_primary = color,
            "text_secondary" => self.text_secondary = color,
            "muted" => self.muted = color,
            "divider" => self.divider = color,
            "dot" => self.dot = color,
            "state_ready" => self.state_ready = color,
            "state_work" => self.state_work = color,
            "state_tool" => self.state_tool = color,
            "state_ask" => self.state_ask = color,
            "state_review" => self.state_review = color,
            "state_auth" => self.state_auth = color,
            "state_err" => self.state_err = color,
            "workspace" => self.workspace = color,
            "branch" => self.branch = color,
            "cost" => self.cost = color,
            "healthy" => self.healthy = color,
            "warn" => self.warn = color,
            "danger" => self.danger = color,
            "bar_empty_healthy" => self.bar_empty_healthy = color,
            "bar_empty_warn" => self.bar_empty_warn = color,
            "bar_empty_danger" => self.bar_empty_danger = color,
            "pill_ready_fg" => self.pill_ready_fg = color,
            "pill_ready_bg" => self.pill_ready_bg = color,
            "pill_work_fg" => self.pill_work_fg = color,
            "pill_work_bg" => self.pill_work_bg = color,
            "pill_tool_fg" => self.pill_tool_fg = color,
            "pill_tool_bg" => self.pill_tool_bg = color,
            "pill_ask_fg" => self.pill_ask_fg = color,
            "pill_ask_bg" => self.pill_ask_bg = color,
            "pill_review_fg" => self.pill_review_fg = color,
            "pill_review_bg" => self.pill_review_bg = color,
            "pill_auth_fg" => self.pill_auth_fg = color,
            "pill_auth_bg" => self.pill_auth_bg = color,
            "pill_err_fg" => self.pill_err_fg = color,
            "pill_err_bg" => self.pill_err_bg = color,
            "pill_mode_fg" => self.pill_mode_fg = color,
            "pill_mode_bg" => self.pill_mode_bg = color,
            _ => return false,
        }
        true
    }
}

/// Checks `COLORTERM` (`truecolor` / `24bit`) or truecolor `TERM` suffixes (`-direct`, `-truecolor`).
pub fn supports_truecolor() -> bool {
    supports_truecolor_env(
        env::var("COLORTERM").ok().as_deref(),
        env::var("TERM").ok().as_deref(),
    )
}

/// Pure helper evaluating truecolor support from `COLORTERM` and `TERM` values.
pub fn supports_truecolor_env(colorterm: Option<&str>, term: Option<&str>) -> bool {
    if colorterm.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "truecolor" | "24bit"
        )
    }) {
        return true;
    }
    term.is_some_and(|v| {
        let lower = v.trim().to_ascii_lowercase();
        lower.ends_with("-direct") || lower.ends_with("-truecolor")
    })
}

/// Resolves a theme palette by name, model metadata (for `chameleon`), overrides, and terminal capability.
pub fn resolve(
    name: &str,
    model_id: &str,
    display_name: &str,
    overrides: &BTreeMap<String, String>,
    supports_truecolor: bool,
) -> Palette {
    let key = name.trim().to_ascii_lowercase();
    let mut palette = match key.as_str() {
        "" | "auto" => {
            if supports_truecolor {
                antigravity()
            } else {
                ansi16()
            }
        }
        "antigravity" => antigravity(),
        "catppuccin-mocha" => catppuccin_mocha(),
        "catppuccin-latte" => catppuccin_latte(),
        "tokyo-night" => tokyo_night(),
        "gruvbox" => gruvbox(),
        "dracula" => dracula(),
        "nord" => nord(),
        "cyberpunk" => cyberpunk(),
        "mono" => mono(),
        "ansi16" => ansi16(),
        "chameleon" => resolve_chameleon(model_id, display_name),
        _ => {
            if supports_truecolor {
                antigravity()
            } else {
                ansi16()
            }
        }
    };

    for (k, v) in overrides {
        if let Some(color) = Color::from_hex(v) {
            let _ = palette.apply_override(k, color);
        }
    }

    palette
}

/// Resolves a model-reactive palette from `model_id` and `display_name`.
pub fn resolve_chameleon(model_id: &str, display_name: &str) -> Palette {
    let combined = format!(
        "{} {}",
        model_id.to_ascii_lowercase(),
        display_name.to_ascii_lowercase()
    );

    if combined.contains("orchestrator") {
        chameleon_orchestrator()
    } else if combined.contains("neon") {
        chameleon_neon()
    } else if combined.contains("carbon") {
        chameleon_carbon()
    } else if combined.contains("helium") {
        chameleon_helium()
    } else if combined.contains("hydrogen") {
        chameleon_hydrogen()
    } else if combined.contains("argon") {
        chameleon_argon()
    } else {
        antigravity()
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

/// Default Antigravity palette matching the existing `src/render.rs` ANSI constants byte-for-byte.
pub fn antigravity() -> Palette {
    let dark_ink = rgb(15, 23, 42); // #0f172a
    let emerald = rgb(52, 211, 153); // #34d399
    let sky = rgb(56, 189, 248); // #38bdf8
    let blue = rgb(96, 165, 250); // #60a5fa
    let amber = rgb(245, 158, 11); // #f59e0b
    let yellow = rgb(251, 191, 36); // #fbbf24
    let bright_yellow = rgb(252, 211, 77); // #fcd34d
    let coral = rgb(248, 113, 113); // #f87171
    let violet = rgb(192, 132, 252); // #c084fc

    Palette {
        name: "antigravity",
        is_ansi16: false,
        text_primary: rgb(226, 232, 240),   // #e2e8f0
        text_secondary: rgb(203, 213, 225), // #cbd5e1
        muted: rgb(139, 149, 165),          // #8b95a5
        divider: rgb(71, 85, 105),          // #475569
        dot: rgb(100, 116, 139),            // #64748b
        state_ready: emerald,
        state_work: sky,
        state_tool: yellow,
        state_ask: bright_yellow,
        state_review: violet,
        state_auth: blue,
        state_err: coral,
        workspace: sky,
        branch: emerald,
        cost: amber,
        healthy: emerald,
        warn: yellow,
        danger: coral,
        bar_empty_healthy: rgb(36, 66, 59), // #24423b
        bar_empty_warn: rgb(72, 58, 30),    // #483a1e
        bar_empty_danger: rgb(74, 38, 44),  // #4a262c
        pill_ready_fg: dark_ink,
        pill_ready_bg: emerald,
        pill_work_fg: dark_ink,
        pill_work_bg: sky,
        pill_tool_fg: dark_ink,
        pill_tool_bg: yellow,
        pill_ask_fg: dark_ink,
        pill_ask_bg: bright_yellow,
        pill_review_fg: dark_ink,
        pill_review_bg: violet,
        pill_auth_fg: dark_ink,
        pill_auth_bg: blue,
        pill_err_fg: dark_ink,
        pill_err_bg: coral,
        pill_mode_fg: rgb(226, 232, 240),
        pill_mode_bg: rgb(51, 65, 85),
    }
}

pub fn catppuccin_mocha() -> Palette {
    let crust = rgb(17, 17, 27);
    let green = rgb(166, 227, 161);
    let sky = rgb(137, 220, 235);
    let blue = rgb(137, 180, 250);
    let yellow = rgb(249, 226, 175);
    let peach = rgb(250, 179, 135);
    let red = rgb(243, 139, 168);
    let mauve = rgb(203, 166, 247);

    Palette {
        name: "catppuccin-mocha",
        is_ansi16: false,
        text_primary: rgb(205, 214, 244),
        text_secondary: rgb(186, 194, 222),
        muted: rgb(147, 153, 178),
        divider: rgb(88, 91, 112),
        dot: rgb(108, 112, 134),
        state_ready: green,
        state_work: sky,
        state_tool: yellow,
        state_ask: peach,
        state_review: mauve,
        state_auth: blue,
        state_err: red,
        workspace: blue,
        branch: green,
        cost: peach,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(49, 64, 58),
        bar_empty_warn: rgb(72, 65, 50),
        bar_empty_danger: rgb(74, 45, 56),
        pill_ready_fg: crust,
        pill_ready_bg: green,
        pill_work_fg: crust,
        pill_work_bg: sky,
        pill_tool_fg: crust,
        pill_tool_bg: yellow,
        pill_ask_fg: crust,
        pill_ask_bg: peach,
        pill_review_fg: crust,
        pill_review_bg: mauve,
        pill_auth_fg: crust,
        pill_auth_bg: blue,
        pill_err_fg: crust,
        pill_err_bg: red,
        pill_mode_fg: rgb(205, 214, 244),
        pill_mode_bg: rgb(49, 50, 68),
    }
}

/// High-contrast light terminal theme with dark text and light-tinted empty bar slots.
pub fn catppuccin_latte() -> Palette {
    let base = rgb(239, 241, 245);
    let green = rgb(64, 160, 43);
    let sky = rgb(4, 165, 229);
    let blue = rgb(30, 102, 245);
    let yellow = rgb(223, 142, 29);
    let peach = rgb(254, 100, 11);
    let red = rgb(210, 15, 57);
    let mauve = rgb(136, 57, 239);

    Palette {
        name: "catppuccin-latte",
        is_ansi16: false,
        text_primary: rgb(76, 79, 105),
        text_secondary: rgb(92, 95, 119),
        muted: rgb(108, 111, 133),
        divider: rgb(172, 176, 190),
        dot: rgb(140, 143, 161),
        state_ready: green,
        state_work: sky,
        state_tool: yellow,
        state_ask: peach,
        state_review: mauve,
        state_auth: blue,
        state_err: red,
        workspace: blue,
        branch: green,
        cost: peach,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(206, 226, 202),
        bar_empty_warn: rgb(237, 221, 195),
        bar_empty_danger: rgb(237, 200, 208),
        pill_ready_fg: base,
        pill_ready_bg: green,
        pill_work_fg: base,
        pill_work_bg: sky,
        pill_tool_fg: base,
        pill_tool_bg: yellow,
        pill_ask_fg: base,
        pill_ask_bg: peach,
        pill_review_fg: base,
        pill_review_bg: mauve,
        pill_auth_fg: base,
        pill_auth_bg: blue,
        pill_err_fg: base,
        pill_err_bg: red,
        pill_mode_fg: rgb(76, 79, 105),
        pill_mode_bg: rgb(204, 208, 218),
    }
}

pub fn tokyo_night() -> Palette {
    let dark = rgb(26, 27, 38);
    let green = rgb(158, 206, 106);
    let cyan = rgb(125, 207, 255);
    let blue = rgb(122, 162, 247);
    let yellow = rgb(224, 175, 104);
    let orange = rgb(255, 158, 100);
    let red = rgb(247, 118, 142);
    let purple = rgb(187, 154, 247);

    Palette {
        name: "tokyo-night",
        is_ansi16: false,
        text_primary: rgb(192, 202, 245),
        text_secondary: rgb(169, 177, 214),
        muted: rgb(120, 124, 153),
        divider: rgb(65, 72, 104),
        dot: rgb(86, 95, 137),
        state_ready: green,
        state_work: cyan,
        state_tool: yellow,
        state_ask: orange,
        state_review: purple,
        state_auth: blue,
        state_err: red,
        workspace: cyan,
        branch: green,
        cost: orange,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(47, 61, 46),
        bar_empty_warn: rgb(68, 56, 40),
        bar_empty_danger: rgb(72, 41, 52),
        pill_ready_fg: dark,
        pill_ready_bg: green,
        pill_work_fg: dark,
        pill_work_bg: cyan,
        pill_tool_fg: dark,
        pill_tool_bg: yellow,
        pill_ask_fg: dark,
        pill_ask_bg: orange,
        pill_review_fg: dark,
        pill_review_bg: purple,
        pill_auth_fg: dark,
        pill_auth_bg: blue,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(192, 202, 245),
        pill_mode_bg: rgb(41, 46, 66),
    }
}

pub fn gruvbox() -> Palette {
    let dark = rgb(40, 40, 40);
    let green = rgb(184, 187, 38);
    let aqua = rgb(142, 192, 124);
    let blue = rgb(131, 165, 152);
    let yellow = rgb(250, 189, 47);
    let orange = rgb(254, 128, 25);
    let red = rgb(251, 73, 52);
    let purple = rgb(211, 134, 155);

    Palette {
        name: "gruvbox",
        is_ansi16: false,
        text_primary: rgb(235, 219, 178),
        text_secondary: rgb(213, 196, 161),
        muted: rgb(168, 153, 132),
        divider: rgb(102, 92, 84),
        dot: rgb(124, 111, 100),
        state_ready: green,
        state_work: aqua,
        state_tool: yellow,
        state_ask: orange,
        state_review: purple,
        state_auth: blue,
        state_err: red,
        workspace: blue,
        branch: aqua,
        cost: orange,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(62, 64, 34),
        bar_empty_warn: rgb(79, 63, 31),
        bar_empty_danger: rgb(80, 39, 34),
        pill_ready_fg: dark,
        pill_ready_bg: green,
        pill_work_fg: dark,
        pill_work_bg: aqua,
        pill_tool_fg: dark,
        pill_tool_bg: yellow,
        pill_ask_fg: dark,
        pill_ask_bg: orange,
        pill_review_fg: dark,
        pill_review_bg: purple,
        pill_auth_fg: dark,
        pill_auth_bg: blue,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(235, 219, 178),
        pill_mode_bg: rgb(60, 56, 54),
    }
}

pub fn dracula() -> Palette {
    let dark = rgb(40, 42, 54);
    let green = rgb(80, 250, 123);
    let cyan = rgb(139, 233, 253);
    let purple = rgb(189, 147, 249);
    let yellow = rgb(241, 250, 140);
    let orange = rgb(255, 184, 108);
    let red = rgb(255, 85, 85);
    let pink = rgb(255, 121, 198);

    Palette {
        name: "dracula",
        is_ansi16: false,
        text_primary: rgb(248, 248, 242),
        text_secondary: rgb(216, 222, 233),
        muted: rgb(148, 163, 194),
        divider: rgb(68, 71, 90),
        dot: rgb(98, 114, 164),
        state_ready: green,
        state_work: cyan,
        state_tool: yellow,
        state_ask: orange,
        state_review: pink,
        state_auth: purple,
        state_err: red,
        workspace: cyan,
        branch: green,
        cost: orange,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(42, 71, 56),
        bar_empty_warn: rgb(74, 74, 52),
        bar_empty_danger: rgb(78, 42, 48),
        pill_ready_fg: dark,
        pill_ready_bg: green,
        pill_work_fg: dark,
        pill_work_bg: cyan,
        pill_tool_fg: dark,
        pill_tool_bg: yellow,
        pill_ask_fg: dark,
        pill_ask_bg: orange,
        pill_review_fg: dark,
        pill_review_bg: pink,
        pill_auth_fg: dark,
        pill_auth_bg: purple,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(248, 248, 242),
        pill_mode_bg: rgb(68, 71, 90),
    }
}

pub fn nord() -> Palette {
    let dark = rgb(46, 52, 64);
    let green = rgb(163, 190, 140);
    let frost = rgb(136, 192, 208);
    let blue = rgb(129, 161, 193);
    let yellow = rgb(235, 203, 139);
    let orange = rgb(208, 135, 112);
    let red = rgb(191, 97, 106);
    let purple = rgb(180, 142, 173);

    Palette {
        name: "nord",
        is_ansi16: false,
        text_primary: rgb(236, 239, 244),
        text_secondary: rgb(216, 222, 233),
        muted: rgb(143, 155, 174),
        divider: rgb(76, 86, 106),
        dot: rgb(97, 110, 136),
        state_ready: green,
        state_work: frost,
        state_tool: yellow,
        state_ask: orange,
        state_review: purple,
        state_auth: blue,
        state_err: red,
        workspace: frost,
        branch: green,
        cost: yellow,
        healthy: green,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(58, 70, 62),
        bar_empty_warn: rgb(76, 68, 56),
        bar_empty_danger: rgb(74, 52, 58),
        pill_ready_fg: dark,
        pill_ready_bg: green,
        pill_work_fg: dark,
        pill_work_bg: frost,
        pill_tool_fg: dark,
        pill_tool_bg: yellow,
        pill_ask_fg: dark,
        pill_ask_bg: orange,
        pill_review_fg: dark,
        pill_review_bg: purple,
        pill_auth_fg: dark,
        pill_auth_bg: blue,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(236, 239, 244),
        pill_mode_bg: rgb(59, 66, 82),
    }
}

pub fn cyberpunk() -> Palette {
    let dark = rgb(13, 10, 26);
    let mint = rgb(0, 255, 159);
    let cyan = rgb(0, 240, 255);
    let blue = rgb(88, 166, 255);
    let yellow = rgb(252, 238, 10);
    let orange = rgb(255, 149, 0);
    let red = rgb(255, 42, 109);
    let magenta = rgb(255, 0, 229);

    Palette {
        name: "cyberpunk",
        is_ansi16: false,
        text_primary: rgb(240, 248, 255),
        text_secondary: rgb(198, 214, 245),
        muted: rgb(130, 122, 166),
        divider: rgb(78, 42, 110),
        dot: rgb(118, 66, 158),
        state_ready: mint,
        state_work: cyan,
        state_tool: yellow,
        state_ask: orange,
        state_review: magenta,
        state_auth: blue,
        state_err: red,
        workspace: cyan,
        branch: mint,
        cost: yellow,
        healthy: mint,
        warn: yellow,
        danger: red,
        bar_empty_healthy: rgb(18, 68, 56),
        bar_empty_warn: rgb(74, 68, 18),
        bar_empty_danger: rgb(78, 22, 44),
        pill_ready_fg: dark,
        pill_ready_bg: mint,
        pill_work_fg: dark,
        pill_work_bg: cyan,
        pill_tool_fg: dark,
        pill_tool_bg: yellow,
        pill_ask_fg: dark,
        pill_ask_bg: orange,
        pill_review_fg: dark,
        pill_review_bg: magenta,
        pill_auth_fg: dark,
        pill_auth_bg: blue,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(240, 248, 255),
        pill_mode_bg: rgb(56, 26, 82),
    }
}

pub fn mono() -> Palette {
    let dark = rgb(20, 20, 20);
    let white = rgb(245, 245, 245);
    let light = rgb(212, 212, 212);
    let mid = rgb(163, 163, 163);
    let dim = rgb(115, 115, 115);
    let line = rgb(82, 82, 82);
    let slot = rgb(52, 52, 52);

    Palette {
        name: "mono",
        is_ansi16: false,
        text_primary: white,
        text_secondary: light,
        muted: mid,
        divider: line,
        dot: dim,
        state_ready: white,
        state_work: light,
        state_tool: light,
        state_ask: white,
        state_review: mid,
        state_auth: mid,
        state_err: white,
        workspace: light,
        branch: mid,
        cost: light,
        healthy: light,
        warn: mid,
        danger: white,
        bar_empty_healthy: slot,
        bar_empty_warn: slot,
        bar_empty_danger: slot,
        pill_ready_fg: dark,
        pill_ready_bg: white,
        pill_work_fg: dark,
        pill_work_bg: light,
        pill_tool_fg: dark,
        pill_tool_bg: light,
        pill_ask_fg: dark,
        pill_ask_bg: white,
        pill_review_fg: dark,
        pill_review_bg: mid,
        pill_auth_fg: dark,
        pill_auth_bg: mid,
        pill_err_fg: dark,
        pill_err_bg: white,
        pill_mode_fg: white,
        pill_mode_bg: line,
    }
}

/// Standard 16-color SGR palette (`is_ansi16: true`); never emits 24-bit RGB sequences.
pub fn ansi16() -> Palette {
    let black = Color::Ansi16(0);
    let red = Color::Ansi16(1);
    let green = Color::Ansi16(2);
    let yellow = Color::Ansi16(3);
    let blue = Color::Ansi16(4);
    let magenta = Color::Ansi16(5);
    let cyan = Color::Ansi16(6);
    let white = Color::Ansi16(7);
    let bright_black = Color::Ansi16(8);
    let bright_red = Color::Ansi16(9);
    let bright_green = Color::Ansi16(10);
    let bright_yellow = Color::Ansi16(11);
    let bright_blue = Color::Ansi16(12);
    let bright_magenta = Color::Ansi16(13);
    let bright_cyan = Color::Ansi16(14);
    let bright_white = Color::Ansi16(15);

    Palette {
        name: "ansi16",
        is_ansi16: true,
        text_primary: bright_white,
        text_secondary: white,
        muted: bright_black,
        divider: bright_black,
        dot: bright_black,
        state_ready: bright_green,
        state_work: bright_cyan,
        state_tool: bright_yellow,
        state_ask: yellow,
        state_review: bright_magenta,
        state_auth: bright_blue,
        state_err: bright_red,
        workspace: cyan,
        branch: green,
        cost: yellow,
        healthy: bright_green,
        warn: bright_yellow,
        danger: bright_red,
        bar_empty_healthy: bright_black,
        bar_empty_warn: bright_black,
        bar_empty_danger: bright_black,
        pill_ready_fg: black,
        pill_ready_bg: green,
        pill_work_fg: black,
        pill_work_bg: cyan,
        pill_tool_fg: black,
        pill_tool_bg: yellow,
        pill_ask_fg: black,
        pill_ask_bg: bright_yellow,
        pill_review_fg: black,
        pill_review_bg: magenta,
        pill_auth_fg: black,
        pill_auth_bg: blue,
        pill_err_fg: black,
        pill_err_bg: red,
        pill_mode_fg: bright_white,
        pill_mode_bg: bright_black,
    }
}

/// Chameleon preset for `neon`: Electric Cyan & Neon Magenta.
fn chameleon_neon() -> Palette {
    let dark = rgb(12, 18, 28);
    let cyan = rgb(0, 245, 255); // #00f5ff
    let magenta = rgb(255, 45, 210); // #ff2dd2
    let mint = rgb(52, 245, 197);
    let amber = rgb(255, 209, 102);
    let coral = rgb(255, 77, 109);

    Palette {
        name: "chameleon-neon",
        is_ansi16: false,
        text_primary: rgb(232, 248, 255),
        text_secondary: rgb(196, 224, 240),
        muted: rgb(120, 148, 172),
        divider: rgb(58, 86, 114),
        dot: rgb(88, 118, 148),
        state_ready: cyan,
        state_work: magenta,
        state_tool: amber,
        state_ask: amber,
        state_review: magenta,
        state_auth: cyan,
        state_err: coral,
        workspace: cyan,
        branch: mint,
        cost: amber,
        healthy: cyan,
        warn: amber,
        danger: coral,
        bar_empty_healthy: rgb(18, 66, 74),
        bar_empty_warn: rgb(74, 62, 34),
        bar_empty_danger: rgb(76, 32, 46),
        pill_ready_fg: dark,
        pill_ready_bg: cyan,
        pill_work_fg: dark,
        pill_work_bg: magenta,
        pill_tool_fg: dark,
        pill_tool_bg: amber,
        pill_ask_fg: dark,
        pill_ask_bg: amber,
        pill_review_fg: dark,
        pill_review_bg: magenta,
        pill_auth_fg: dark,
        pill_auth_bg: cyan,
        pill_err_fg: dark,
        pill_err_bg: coral,
        pill_mode_fg: rgb(232, 248, 255),
        pill_mode_bg: rgb(42, 62, 88),
    }
}

/// Chameleon preset for `carbon`: Stealth Graphite & Warm Amber-Gold.
fn chameleon_carbon() -> Palette {
    let dark = rgb(20, 20, 22);
    let gold = rgb(245, 190, 75); // #f5be4b
    let amber = rgb(232, 152, 40);
    let graphite = rgb(148, 154, 162);
    let sage = rgb(134, 199, 158);
    let red = rgb(239, 98, 98);

    Palette {
        name: "chameleon-carbon",
        is_ansi16: false,
        text_primary: rgb(232, 232, 228),
        text_secondary: rgb(196, 196, 190),
        muted: graphite,
        divider: rgb(78, 82, 88),
        dot: rgb(104, 108, 114),
        state_ready: gold,
        state_work: amber,
        state_tool: gold,
        state_ask: rgb(252, 211, 77),
        state_review: graphite,
        state_auth: amber,
        state_err: red,
        workspace: gold,
        branch: sage,
        cost: amber,
        healthy: sage,
        warn: gold,
        danger: red,
        bar_empty_healthy: rgb(46, 62, 52),
        bar_empty_warn: rgb(74, 60, 32),
        bar_empty_danger: rgb(72, 40, 40),
        pill_ready_fg: dark,
        pill_ready_bg: gold,
        pill_work_fg: dark,
        pill_work_bg: amber,
        pill_tool_fg: dark,
        pill_tool_bg: gold,
        pill_ask_fg: dark,
        pill_ask_bg: rgb(252, 211, 77),
        pill_review_fg: dark,
        pill_review_bg: graphite,
        pill_auth_fg: dark,
        pill_auth_bg: amber,
        pill_err_fg: dark,
        pill_err_bg: red,
        pill_mode_fg: rgb(232, 232, 228),
        pill_mode_bg: rgb(56, 58, 62),
    }
}

/// Chameleon preset for `helium`: Crisp Sky & Solar Mint.
fn chameleon_helium() -> Palette {
    let dark = rgb(14, 24, 34);
    let sky = rgb(104, 208, 255); // #68d0ff
    let mint = rgb(94, 242, 184); // #5ef2b8
    let sun = rgb(253, 224, 71);
    let blue = rgb(96, 165, 250);
    let coral = rgb(251, 113, 133);

    Palette {
        name: "chameleon-helium",
        is_ansi16: false,
        text_primary: rgb(236, 248, 255),
        text_secondary: rgb(198, 224, 240),
        muted: rgb(134, 164, 184),
        divider: rgb(68, 98, 118),
        dot: rgb(98, 128, 148),
        state_ready: mint,
        state_work: sky,
        state_tool: sun,
        state_ask: sun,
        state_review: blue,
        state_auth: sky,
        state_err: coral,
        workspace: sky,
        branch: mint,
        cost: sun,
        healthy: mint,
        warn: sun,
        danger: coral,
        bar_empty_healthy: rgb(32, 70, 58),
        bar_empty_warn: rgb(74, 66, 28),
        bar_empty_danger: rgb(76, 38, 48),
        pill_ready_fg: dark,
        pill_ready_bg: mint,
        pill_work_fg: dark,
        pill_work_bg: sky,
        pill_tool_fg: dark,
        pill_tool_bg: sun,
        pill_ask_fg: dark,
        pill_ask_bg: sun,
        pill_review_fg: dark,
        pill_review_bg: blue,
        pill_auth_fg: dark,
        pill_auth_bg: sky,
        pill_err_fg: dark,
        pill_err_bg: coral,
        pill_mode_fg: rgb(236, 248, 255),
        pill_mode_bg: rgb(42, 68, 86),
    }
}

/// Chameleon preset for `hydrogen`: Ice Blue & Crisp White.
fn chameleon_hydrogen() -> Palette {
    let dark = rgb(14, 22, 34);
    let ice = rgb(186, 230, 253); // #bae6fd
    let white = rgb(248, 250, 252); // #f8fafc
    let sky = rgb(125, 211, 252);
    let amber = rgb(252, 211, 77);
    let coral = rgb(248, 113, 113);

    Palette {
        name: "chameleon-hydrogen",
        is_ansi16: false,
        text_primary: white,
        text_secondary: rgb(219, 234, 254),
        muted: rgb(148, 163, 184),
        divider: rgb(71, 85, 105),
        dot: rgb(100, 116, 139),
        state_ready: ice,
        state_work: sky,
        state_tool: amber,
        state_ask: amber,
        state_review: white,
        state_auth: sky,
        state_err: coral,
        workspace: ice,
        branch: white,
        cost: amber,
        healthy: ice,
        warn: amber,
        danger: coral,
        bar_empty_healthy: rgb(42, 64, 78),
        bar_empty_warn: rgb(72, 60, 32),
        bar_empty_danger: rgb(74, 38, 44),
        pill_ready_fg: dark,
        pill_ready_bg: ice,
        pill_work_fg: dark,
        pill_work_bg: sky,
        pill_tool_fg: dark,
        pill_tool_bg: amber,
        pill_ask_fg: dark,
        pill_ask_bg: amber,
        pill_review_fg: dark,
        pill_review_bg: white,
        pill_auth_fg: dark,
        pill_auth_bg: sky,
        pill_err_fg: dark,
        pill_err_bg: coral,
        pill_mode_fg: white,
        pill_mode_bg: rgb(51, 65, 85),
    }
}

/// Chameleon preset for `argon`: Plasma Violet & Indigo.
fn chameleon_argon() -> Palette {
    let dark = rgb(18, 14, 34);
    let violet = rgb(196, 132, 255); // #c484ff
    let indigo = rgb(129, 140, 248); // #818cf8
    let cyan = rgb(103, 232, 249);
    let amber = rgb(251, 191, 36);
    let rose = rgb(251, 113, 133);

    Palette {
        name: "chameleon-argon",
        is_ansi16: false,
        text_primary: rgb(238, 242, 255),
        text_secondary: rgb(210, 214, 248),
        muted: rgb(148, 146, 188),
        divider: rgb(76, 70, 118),
        dot: rgb(106, 98, 152),
        state_ready: violet,
        state_work: indigo,
        state_tool: amber,
        state_ask: amber,
        state_review: violet,
        state_auth: indigo,
        state_err: rose,
        workspace: indigo,
        branch: cyan,
        cost: amber,
        healthy: cyan,
        warn: amber,
        danger: rose,
        bar_empty_healthy: rgb(32, 62, 72),
        bar_empty_warn: rgb(72, 58, 30),
        bar_empty_danger: rgb(76, 36, 48),
        pill_ready_fg: dark,
        pill_ready_bg: violet,
        pill_work_fg: dark,
        pill_work_bg: indigo,
        pill_tool_fg: dark,
        pill_tool_bg: amber,
        pill_ask_fg: dark,
        pill_ask_bg: amber,
        pill_review_fg: dark,
        pill_review_bg: violet,
        pill_auth_fg: dark,
        pill_auth_bg: indigo,
        pill_err_fg: dark,
        pill_err_bg: rose,
        pill_mode_fg: rgb(238, 242, 255),
        pill_mode_bg: rgb(56, 48, 92),
    }
}

/// Chameleon preset for `orchestrator`: Dual-tone Gold + Cyan badge.
fn chameleon_orchestrator() -> Palette {
    let dark = rgb(16, 22, 32);
    let gold = rgb(251, 191, 36); // #fbbf24
    let cyan = rgb(34, 211, 238); // #22d3ee
    let emerald = rgb(52, 211, 153);
    let coral = rgb(248, 113, 113);

    Palette {
        name: "chameleon-orchestrator",
        is_ansi16: false,
        text_primary: rgb(241, 245, 249),
        text_secondary: rgb(203, 213, 225),
        muted: rgb(148, 163, 184),
        divider: rgb(71, 85, 105),
        dot: rgb(100, 116, 139),
        state_ready: gold,
        state_work: cyan,
        state_tool: gold,
        state_ask: rgb(253, 224, 71),
        state_review: cyan,
        state_auth: cyan,
        state_err: coral,
        workspace: cyan,
        branch: emerald,
        cost: gold,
        healthy: emerald,
        warn: gold,
        danger: coral,
        bar_empty_healthy: rgb(32, 66, 58),
        bar_empty_warn: rgb(74, 58, 26),
        bar_empty_danger: rgb(74, 38, 44),
        pill_ready_fg: dark,
        pill_ready_bg: gold,
        pill_work_fg: dark,
        pill_work_bg: cyan,
        pill_tool_fg: dark,
        pill_tool_bg: gold,
        pill_ask_fg: dark,
        pill_ask_bg: rgb(253, 224, 71),
        pill_review_fg: dark,
        pill_review_bg: cyan,
        pill_auth_fg: dark,
        pill_auth_bg: cyan,
        pill_err_fg: dark,
        pill_err_bg: coral,
        pill_mode_fg: gold,
        pill_mode_bg: rgb(22, 58, 72),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette_colors(p: &Palette) -> Vec<Color> {
        vec![
            p.text_primary,
            p.text_secondary,
            p.muted,
            p.divider,
            p.dot,
            p.state_ready,
            p.state_work,
            p.state_tool,
            p.state_ask,
            p.state_review,
            p.state_auth,
            p.state_err,
            p.workspace,
            p.branch,
            p.cost,
            p.healthy,
            p.warn,
            p.danger,
            p.bar_empty_healthy,
            p.bar_empty_warn,
            p.bar_empty_danger,
            p.pill_ready_fg,
            p.pill_ready_bg,
            p.pill_work_fg,
            p.pill_work_bg,
            p.pill_tool_fg,
            p.pill_tool_bg,
            p.pill_ask_fg,
            p.pill_ask_bg,
            p.pill_review_fg,
            p.pill_review_bg,
            p.pill_auth_fg,
            p.pill_auth_bg,
            p.pill_err_fg,
            p.pill_err_bg,
            p.pill_mode_fg,
            p.pill_mode_bg,
        ]
    }

    #[test]
    fn color_sgr_formatting_and_hex_parsing() {
        let rgb = Color::from_hex("#34d399").expect("valid hex");
        assert_eq!(rgb.rgb(), Some((52, 211, 153)));
        assert_eq!(rgb.fg(), "\x1b[38;2;52;211;153m");
        assert_eq!(rgb.bg(), "\x1b[48;2;52;211;153m");
        assert_eq!(Color::from_hex("34D399"), Some(rgb));
        assert_eq!(Color::from_hex("#12345"), None);
        assert_eq!(Color::from_hex("zzzzzz"), None);
        assert_eq!(Color::from_hex(""), None);

        assert_eq!(Color::Ansi16(0).fg(), "\x1b[30m");
        assert_eq!(Color::Ansi16(7).fg(), "\x1b[37m");
        assert_eq!(Color::Ansi16(8).fg(), "\x1b[90m");
        assert_eq!(Color::Ansi16(15).fg(), "\x1b[97m");
        assert_eq!(Color::Ansi16(0).bg(), "\x1b[40m");
        assert_eq!(Color::Ansi16(7).bg(), "\x1b[47m");
        assert_eq!(Color::Ansi16(8).bg(), "\x1b[100m");
        assert_eq!(Color::Ansi16(15).bg(), "\x1b[107m");
        assert_eq!(Color::Ansi16(16).fg(), "");
        assert_eq!(Color::Ansi16(16).bg(), "");
        assert_eq!(Color::Ansi16(2).rgb(), None);

        assert_eq!(Color::Default.fg(), "");
        assert_eq!(Color::Default.bg(), "");
        assert_eq!(Color::Default.rgb(), None);
    }

    #[test]
    fn antigravity_matches_render_rs_constants_exactly() {
        let p = antigravity();
        assert!(!p.is_ansi16);
        assert_eq!(p.text_primary.fg(), "\x1b[38;2;226;232;240m");
        assert_eq!(p.text_secondary.fg(), "\x1b[38;2;203;213;225m");
        assert_eq!(p.muted.fg(), "\x1b[38;2;139;149;165m");
        assert_eq!(p.dot.fg(), "\x1b[38;2;100;116;139m");
        assert_eq!(p.divider.fg(), "\x1b[38;2;71;85;105m");

        assert_eq!(p.state_ready.fg(), "\x1b[38;2;52;211;153m");
        assert_eq!(p.state_work.fg(), "\x1b[38;2;56;189;248m");
        assert_eq!(p.state_tool.fg(), "\x1b[38;2;251;191;36m");
        assert_eq!(p.state_ask.fg(), "\x1b[38;2;252;211;77m");
        assert_eq!(p.state_review.fg(), "\x1b[38;2;192;132;252m");
        assert_eq!(p.state_auth.fg(), "\x1b[38;2;96;165;250m");
        assert_eq!(p.state_err.fg(), "\x1b[38;2;248;113;113m");

        assert_eq!(p.workspace.fg(), "\x1b[38;2;56;189;248m");
        assert_eq!(p.branch.fg(), "\x1b[38;2;52;211;153m");
        assert_eq!(p.cost.fg(), "\x1b[38;2;245;158;11m");
        assert_eq!(p.healthy.fg(), "\x1b[38;2;52;211;153m");
        assert_eq!(p.warn.fg(), "\x1b[38;2;251;191;36m");
        assert_eq!(p.danger.fg(), "\x1b[38;2;248;113;113m");

        assert_eq!(p.bar_empty_healthy.fg(), "\x1b[38;2;36;66;59m");
        assert_eq!(p.bar_empty_warn.fg(), "\x1b[38;2;72;58;30m");
        assert_eq!(p.bar_empty_danger.fg(), "\x1b[38;2;74;38;44m");
    }

    #[test]
    fn ansi16_never_emits_truecolor() {
        let p = ansi16();
        assert!(p.is_ansi16);
        for c in palette_colors(&p) {
            assert!(matches!(c, Color::Ansi16(0..=15)));
            assert!(!c.fg().contains("38;2;"));
            assert!(!c.bg().contains("48;2;"));
        }
    }

    #[test]
    fn all_theme_names_resolve_case_insensitively() {
        let empty = BTreeMap::new();
        for name in THEME_NAMES {
            let lower = resolve(name, "gemini-neon", "Gemini Neon", &empty, true);
            let upper = resolve(
                &name.to_ascii_uppercase(),
                "gemini-neon",
                "Gemini Neon",
                &empty,
                true,
            );
            assert_eq!(lower, upper);
        }
        assert!(THEME_NAMES.contains(&"chameleon"));
        assert!(THEME_NAMES.contains(&"ansi16"));
        assert!(THEME_NAMES.contains(&"catppuccin-latte"));
    }

    #[test]
    fn auto_and_empty_respect_truecolor_flag() {
        let empty = BTreeMap::new();
        assert_eq!(resolve("", "", "", &empty, true).name, "antigravity");
        assert_eq!(resolve("auto", "", "", &empty, true).name, "antigravity");
        assert_eq!(resolve("", "", "", &empty, false).name, "ansi16");
        assert_eq!(resolve("AUTO", "", "", &empty, false).name, "ansi16");

        assert!(supports_truecolor_env(Some("truecolor"), None));
        assert!(supports_truecolor_env(Some("24bit"), Some("dumb")));
        assert!(supports_truecolor_env(None, Some("xterm-direct")));
        assert!(!supports_truecolor_env(None, Some("xterm-256color")));
        assert!(!supports_truecolor_env(None, None));
    }

    #[test]
    fn color_tokens_match_palette_apply_override() {
        let mut p = antigravity();
        for token in COLOR_TOKENS {
            assert_eq!(normalize_color_token(token).as_deref(), Some(*token));
            assert!(
                p.apply_override(token, Color::Rgb(1, 2, 3)),
                "COLOR_TOKENS entry {token} rejected by apply_override"
            );
        }
        assert!(normalize_color_token("pill-mode-bg").is_some());
        assert!(normalize_color_token("sky").is_none());
        assert!(is_valid_theme("auto"));
        assert!(is_valid_theme("Tokyo-Night"));
        assert!(!is_valid_theme("solarized"));
    }

    #[test]
    fn catppuccin_latte_is_light_theme() {
        let p = catppuccin_latte();
        let (tr, tg, tb) = p.text_primary.rgb().unwrap();
        assert!(tr < 120 && tg < 120 && tb < 120);
        let (br, bg, bb) = p.bar_empty_healthy.rgb().unwrap();
        assert!(br > 180 && bg > 180 && bb > 180);
    }

    #[test]
    fn chameleon_matches_all_model_families_and_falls_back() {
        assert_eq!(
            resolve_chameleon("gemini-neon-pro", "").name,
            "chameleon-neon"
        );
        assert_eq!(
            resolve_chameleon("", "Gemini Carbon (High)").name,
            "chameleon-carbon"
        );
        assert_eq!(resolve_chameleon("HELIUM-2", "").name, "chameleon-helium");
        assert_eq!(resolve_chameleon("hydrogen", "").name, "chameleon-hydrogen");
        assert_eq!(resolve_chameleon("argon-fast", "").name, "chameleon-argon");
        assert_eq!(
            resolve_chameleon("orchestrator-v1", "").name,
            "chameleon-orchestrator"
        );
        assert_eq!(
            resolve_chameleon("claude-sonnet-4", "Claude Sonnet"),
            antigravity()
        );
        assert_eq!(resolve_chameleon("", ""), antigravity());
    }

    #[test]
    fn resolve_layers_valid_overrides_and_ignores_invalid() {
        let mut overrides = BTreeMap::new();
        overrides.insert("state_ready".to_string(), "#112233".to_string());
        overrides.insert("pill-mode-bg".to_string(), "445566".to_string());
        overrides.insert("invalid_key".to_string(), "#abcdef".to_string());
        overrides.insert("state_err".to_string(), "not-a-color".to_string());

        let base = antigravity();
        let resolved = resolve("antigravity", "", "", &overrides, true);
        assert_eq!(resolved.state_ready, Color::Rgb(0x11, 0x22, 0x33));
        assert_eq!(resolved.pill_mode_bg, Color::Rgb(0x44, 0x55, 0x66));
        assert_eq!(resolved.state_err, base.state_err);
        assert_eq!(resolved.text_primary, base.text_primary);
    }
}
