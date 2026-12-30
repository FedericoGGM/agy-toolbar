use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

pub const TICK_MS: u64 = 300;

const BRAILLE_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ORBIT_FRAMES: &[&str] = &["◐", "◓", "◑", "◒"];
const PULSE_FRAMES: &[&str] = &["∙●∙", "●∙●"];
const WAVE_FRAMES: &[&str] = &["▁", "▃", "▅", "▇", "▅", "▃"];
const ASCII_FRAMES: &[&str] = &["-", "\\", "|", "/"];
const EQUALIZER_FRAMES: &[&str] = &["▁▃▅", "▃▅▇", "▅▇▃", "▇▃▁", "▅▁▃", "▃▇▅"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimMode {
    Off,
    Subtle,
    Full,
}

impl AnimMode {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "subtle" => Self::Subtle,
            "full" => Self::Full,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerStyle {
    Braille,
    Orbit,
    Pulse,
    Wave,
    Ascii,
}

impl SpinnerStyle {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "orbit" => Self::Orbit,
            "pulse" => Self::Pulse,
            "wave" => Self::Wave,
            "ascii" => Self::Ascii,
            _ => Self::Braille,
        }
    }
}

pub fn tick_from_ms(epoch_ms: u64) -> u64 {
    epoch_ms / TICK_MS
}

pub fn current_tick() -> u64 {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    tick_from_ms(ms)
}

pub fn effective_mode(mode: AnimMode, no_color: bool, term: Option<&str>) -> AnimMode {
    if no_color || term == Some("dumb") {
        AnimMode::Off
    } else {
        mode
    }
}

pub fn spinner_frame(style: SpinnerStyle, tick: u64) -> &'static str {
    let frames = match style {
        SpinnerStyle::Braille => BRAILLE_FRAMES,
        SpinnerStyle::Orbit => ORBIT_FRAMES,
        SpinnerStyle::Pulse => PULSE_FRAMES,
        SpinnerStyle::Wave => WAVE_FRAMES,
        SpinnerStyle::Ascii => ASCII_FRAMES,
    };
    frames[(tick as usize) % frames.len()]
}

pub fn equalizer_frame(tick: u64) -> &'static str {
    EQUALIZER_FRAMES[(tick as usize) % EQUALIZER_FRAMES.len()]
}

pub fn is_active_state(state: &str) -> bool {
    matches!(
        state,
        "working" | "tool_use" | "reviewing" | "authenticating" | "initializing"
    )
}

fn lerp_rgb(base: (u8, u8, u8), highlight: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let blend = |a: u8, b: u8| -> u8 {
        (f64::from(a) + (f64::from(b) - f64::from(a)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (
        blend(base.0, highlight.0),
        blend(base.1, highlight.1),
        blend(base.2, highlight.2),
    )
}

pub fn shimmer_text(text: &str, base: (u8, u8, u8), highlight: (u8, u8, u8), tick: u64) -> String {
    let mut out = String::with_capacity(text.len() * 8);
    let mut emitted = false;
    let mut prev_rgb: Option<(u8, u8, u8)> = None;
    let mut idx = 0usize;

    for ch in text.chars() {
        if ch.is_whitespace() {
            out.push(ch);
            continue;
        }
        let phase = idx as f64 * 0.65 - tick as f64 * 0.75;
        let t = 0.5 * (phase.cos() + 1.0);
        let rgb = lerp_rgb(base, highlight, t);
        if prev_rgb != Some(rgb) {
            let _ = write!(out, "\x1b[38;2;{};{};{}m", rgb.0, rgb.1, rgb.2);
            prev_rgb = Some(rgb);
            emitted = true;
        }
        out.push(ch);
        idx += 1;
    }

    if emitted {
        out.push_str("\x1b[0m");
    }
    out
}

pub fn pulse_rgb(base: (u8, u8, u8), highlight: (u8, u8, u8), tick: u64) -> (u8, u8, u8) {
    let phase = tick as f64 * 0.75;
    let t = 0.5 * (phase.cos() + 1.0);
    lerp_rgb(base, highlight, t)
}

pub fn wrap_urgent_blink(s: &str, enabled: bool) -> String {
    if !enabled || s.is_empty() {
        return s.to_string();
    }
    if !s.contains("\x1b[0m") {
        return format!("\x1b[5m{s}\x1b[25m");
    }
    let core = s.strip_suffix("\x1b[0m").unwrap_or(s);
    format!("\x1b[5m{}\x1b[0m", core.replace("\x1b[0m", "\x1b[0;5m"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                for esc in chars.by_ref() {
                    if esc == 'm' {
                        break;
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn anim_mode_from_str_lossy_defaults_to_off() {
        assert_eq!(AnimMode::from_str_lossy("subtle"), AnimMode::Subtle);
        assert_eq!(AnimMode::from_str_lossy(" FULL "), AnimMode::Full);
        assert_eq!(AnimMode::from_str_lossy("off"), AnimMode::Off);
        assert_eq!(AnimMode::from_str_lossy(""), AnimMode::Off);
        assert_eq!(AnimMode::from_str_lossy("unknown"), AnimMode::Off);
    }

    #[test]
    fn spinner_style_from_str_lossy_defaults_to_braille() {
        assert_eq!(SpinnerStyle::from_str_lossy("orbit"), SpinnerStyle::Orbit);
        assert_eq!(SpinnerStyle::from_str_lossy(" Pulse "), SpinnerStyle::Pulse);
        assert_eq!(SpinnerStyle::from_str_lossy("WAVE"), SpinnerStyle::Wave);
        assert_eq!(SpinnerStyle::from_str_lossy("ascii"), SpinnerStyle::Ascii);
        assert_eq!(
            SpinnerStyle::from_str_lossy("braille"),
            SpinnerStyle::Braille
        );
        assert_eq!(SpinnerStyle::from_str_lossy("other"), SpinnerStyle::Braille);
    }

    #[test]
    fn tick_from_ms_divides_by_tick_ms() {
        assert_eq!(tick_from_ms(0), 0);
        assert_eq!(tick_from_ms(TICK_MS - 1), 0);
        assert_eq!(tick_from_ms(TICK_MS), 1);
        assert_eq!(tick_from_ms(TICK_MS * 7 + 42), 7);
    }

    #[test]
    fn effective_mode_gates_on_no_color_and_dumb_term() {
        assert_eq!(
            effective_mode(AnimMode::Full, false, Some("xterm-256color")),
            AnimMode::Full
        );
        assert_eq!(
            effective_mode(AnimMode::Subtle, false, None),
            AnimMode::Subtle
        );
        assert_eq!(
            effective_mode(AnimMode::Full, true, Some("xterm-256color")),
            AnimMode::Off
        );
        assert_eq!(
            effective_mode(AnimMode::Subtle, false, Some("dumb")),
            AnimMode::Off
        );
        assert_eq!(
            effective_mode(AnimMode::Full, true, Some("dumb")),
            AnimMode::Off
        );
    }

    #[test]
    fn spinner_and_equalizer_frames_have_constant_char_width() {
        let styles = [
            (SpinnerStyle::Braille, 1usize),
            (SpinnerStyle::Orbit, 1),
            (SpinnerStyle::Pulse, 3),
            (SpinnerStyle::Wave, 1),
            (SpinnerStyle::Ascii, 1),
        ];

        for (style, expected_width) in styles {
            for tick in 0..20 {
                let frame = spinner_frame(style, tick);
                assert_eq!(
                    frame.chars().count(),
                    expected_width,
                    "style {style:?} tick {tick} frame {frame:?}"
                );
            }
        }

        for tick in 0..20 {
            let frame = equalizer_frame(tick);
            assert_eq!(frame.chars().count(), 3, "tick {tick} frame {frame:?}");
        }
    }

    #[test]
    fn frames_are_deterministic_across_ticks() {
        let styles = [
            SpinnerStyle::Braille,
            SpinnerStyle::Orbit,
            SpinnerStyle::Pulse,
            SpinnerStyle::Wave,
            SpinnerStyle::Ascii,
        ];
        for tick in 0..20 {
            for style in styles {
                assert_eq!(spinner_frame(style, tick), spinner_frame(style, tick));
            }
            assert_eq!(equalizer_frame(tick), equalizer_frame(tick));
        }
        assert_ne!(
            spinner_frame(SpinnerStyle::Braille, 0),
            spinner_frame(SpinnerStyle::Braille, 1)
        );
        assert_ne!(equalizer_frame(0), equalizer_frame(1));
    }

    #[test]
    fn is_active_state_matches_expected_states() {
        for active in [
            "working",
            "tool_use",
            "reviewing",
            "authenticating",
            "initializing",
        ] {
            assert!(is_active_state(active), "{active} should be active");
        }
        for inactive in ["idle", "done", "error", "paused", ""] {
            assert!(!is_active_state(inactive), "{inactive} should be inactive");
        }
    }

    #[test]
    fn shimmer_text_preserves_visible_text_and_changes_per_tick() {
        let input = "Thinking hard...";
        let base = (60, 80, 120);
        let highlight = (220, 240, 255);

        let t0 = shimmer_text(input, base, highlight, 0);
        let t1 = shimmer_text(input, base, highlight, 1);

        assert_eq!(strip_ansi(&t0), input);
        assert_eq!(strip_ansi(&t1), input);
        assert!(t0.ends_with("\x1b[0m"));
        assert!(t1.ends_with("\x1b[0m"));
        assert_ne!(t0, t1);
        assert_eq!(t0, shimmer_text(input, base, highlight, 0));

        assert_eq!(shimmer_text("", base, highlight, 0), "");
        assert_eq!(shimmer_text("   ", base, highlight, 0), "   ");
    }

    #[test]
    fn pulse_rgb_stays_within_bounds_and_varies() {
        let base = (40, 100, 180);
        let highlight = (200, 220, 255);

        let mut seen_distinct = std::collections::HashSet::new();
        for tick in 0..20 {
            let (r, g, b) = pulse_rgb(base, highlight, tick);
            assert!((base.0..=highlight.0).contains(&r), "r={r}");
            assert!((base.1..=highlight.1).contains(&g), "g={g}");
            assert!((base.2..=highlight.2).contains(&b), "b={b}");
            seen_distinct.insert((r, g, b));
        }
        assert!(seen_distinct.len() > 3);
        assert_eq!(
            pulse_rgb(base, highlight, 0),
            (highlight.0, highlight.1, highlight.2)
        );
    }

    #[test]
    fn wrap_urgent_blink_toggles_ansi_blink() {
        assert_eq!(wrap_urgent_blink("ALERT", true), "\x1b[5mALERT\x1b[25m");
        assert_eq!(wrap_urgent_blink("ALERT", false), "ALERT");
        assert_eq!(wrap_urgent_blink("", true), "");
    }

    #[test]
    fn wrap_urgent_blink_preserves_blink_across_multi_span_resets() {
        let pill =
            "\x1b[33m\u{e0b6}\x1b[0m\x1b[43m\x1b[30m\x1b[1mASK\x1b[0m\x1b[33m\u{e0b4}\x1b[0m";
        let blinked = wrap_urgent_blink(pill, true);
        assert_eq!(
            blinked,
            "\x1b[5m\x1b[33m\u{e0b6}\x1b[0;5m\x1b[43m\x1b[30m\x1b[1mASK\x1b[0;5m\x1b[33m\u{e0b4}\x1b[0m"
        );
        assert!(blinked.ends_with("\x1b[0m"));
        assert!(!blinked.strip_suffix("\x1b[0m").unwrap().contains("\x1b[0m"));
        assert_eq!(wrap_urgent_blink(pill, false), pill);
    }
}
