use crate::theme::{self, Color};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const DEFAULT_THEME: &str = "auto";
pub const DEFAULT_STYLE: &str = "minimal";
pub const DEFAULT_LAYOUT: &str = "left";
pub const DEFAULT_BAR: &str = "line";
pub const DEFAULT_ICONS: &str = "none";
pub const DEFAULT_ANIM: &str = "off";
pub const DEFAULT_SPINNER: &str = "braille";
pub const DEFAULT_URGENT_BLINK: bool = true;

pub const PRESET_NAMES: &[&str] = &["default", "nerd", "compact", "ascii"];

const VALID_STYLES: &[&str] = &["minimal", "capsules", "ascii", "compact"];
const VALID_LAYOUTS: &[&str] = &["left", "split"];
const VALID_BARS: &[&str] = &["line", "thin", "blocks", "smooth", "parallelogram", "dots"];
const VALID_ICONS: &[&str] = &["none", "unicode", "nerd"];
const VALID_ANIMS: &[&str] = &["off", "subtle", "full"];
const VALID_SPINNERS: &[&str] = &["braille", "orbit", "pulse", "wave", "ascii"];

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// User configuration loaded from `config.json`, environment variables, and CLI flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolbarConfig {
    pub theme: String,
    pub style: String,
    pub layout: String,
    pub bar: String,
    pub icons: String,
    pub anim: String,
    pub urgent_blink: bool,
    pub spinner: String,
    pub colors: BTreeMap<String, String>,
    pub line1: Option<Vec<String>>,
    pub line2: Option<Vec<String>>,
    #[serde(skip)]
    pub no_color: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME.to_string(),
            style: DEFAULT_STYLE.to_string(),
            layout: DEFAULT_LAYOUT.to_string(),
            bar: DEFAULT_BAR.to_string(),
            icons: DEFAULT_ICONS.to_string(),
            anim: DEFAULT_ANIM.to_string(),
            urgent_blink: DEFAULT_URGENT_BLINK,
            spinner: DEFAULT_SPINNER.to_string(),
            colors: BTreeMap::new(),
            line1: None,
            line2: None,
            no_color: false,
            extra: BTreeMap::new(),
        }
    }
}

impl ToolbarConfig {
    /// Normalizes known enum-like fields, falling back to built-in defaults on unknown values.
    pub fn sanitize(mut self) -> Self {
        let theme = self.theme.trim().to_ascii_lowercase();
        self.theme = if theme.is_empty() {
            DEFAULT_THEME.to_string()
        } else {
            theme
        };

        self.style = normalize_choice(&self.style, VALID_STYLES, DEFAULT_STYLE);
        self.layout = normalize_choice(&self.layout, VALID_LAYOUTS, DEFAULT_LAYOUT);
        self.bar = normalize_choice(&self.bar, VALID_BARS, DEFAULT_BAR);
        if self.bar == "thin" {
            self.bar = "line".to_string();
        }
        self.icons = normalize_choice(&self.icons, VALID_ICONS, DEFAULT_ICONS);
        self.anim = normalize_choice(&self.anim, VALID_ANIMS, DEFAULT_ANIM);
        self.spinner = normalize_choice(&self.spinner, VALID_SPINNERS, DEFAULT_SPINNER);

        self
    }
}

fn normalize_choice(value: &str, valid: &[&str], default: &str) -> String {
    let lower = value.trim().to_ascii_lowercase();
    if valid.contains(&lower.as_str()) {
        lower
    } else {
        default.to_string()
    }
}

/// Optional overrides parsed from CLI flags.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CliOverrides {
    pub theme: Option<String>,
    pub style: Option<String>,
    pub layout: Option<String>,
    pub bar: Option<String>,
    pub icons: Option<String>,
    pub anim: Option<String>,
    pub spinner: Option<String>,
    pub config_path: Option<PathBuf>,
}

impl CliOverrides {
    /// Returns `true` if any visual rendering flag (`--theme`, `--style`, `--layout`, `--bar`, `--icons`, `--anim`, `--spinner`) was set.
    pub fn has_visual_overrides(&self) -> bool {
        self.theme.is_some()
            || self.style.is_some()
            || self.layout.is_some()
            || self.bar.is_some()
            || self.icons.is_some()
            || self.anim.is_some()
            || self.spinner.is_some()
    }
}

/// Optional overrides read from environment variables.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EnvOverrides {
    pub theme: Option<String>,
    pub style: Option<String>,
    pub layout: Option<String>,
    pub bar: Option<String>,
    pub icons: Option<String>,
    pub anim: Option<String>,
    pub spinner: Option<String>,
    pub no_color: bool,
}

impl EnvOverrides {
    /// Reads configuration overrides from the current process environment.
    pub fn from_env() -> Self {
        Self {
            theme: non_empty_env("AGY_TOOLBAR_THEME"),
            style: non_empty_env("AGY_TOOLBAR_STYLE"),
            layout: non_empty_env("AGY_TOOLBAR_LAYOUT"),
            bar: non_empty_env("AGY_TOOLBAR_BAR"),
            icons: non_empty_env("AGY_TOOLBAR_ICONS"),
            anim: non_empty_env("AGY_TOOLBAR_ANIM"),
            spinner: non_empty_env("AGY_TOOLBAR_SPINNER"),
            no_color: env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        }
    }
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Key-value pairs passed to `--set` or expanded from `--preset`.
pub type SetPairs = Vec<(String, String)>;

/// High-level action selected by CLI arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Run(ToolbarConfig),
    Help,
    Version,
    Preview {
        cfg: ToolbarConfig,
        filtered: bool,
        live: bool,
    },
    ListThemes,
    PrintConfig(ToolbarConfig),
    Doctor {
        config_path: Option<PathBuf>,
        cfg: ToolbarConfig,
    },
    Set {
        config_path: Option<PathBuf>,
        pairs: SetPairs,
    },
    Preset {
        config_path: Option<PathBuf>,
        name: String,
    },
}

/// Resolves a named preset (`default`, `nerd`, `compact`, `ascii`) into canonical `(key, value)` pairs.
pub fn preset_pairs(name: &str) -> Result<(&'static str, SetPairs), String> {
    let lower = name.trim().to_ascii_lowercase();
    let (canonical, raw): (&'static str, &[(&str, &str)]) = match lower.as_str() {
        "default" | "clean" => (
            "default",
            &[
                ("theme", "auto"),
                ("style", "minimal"),
                ("bar", "line"),
                ("icons", "unicode"),
                ("anim", "subtle"),
                ("spinner", "braille"),
            ],
        ),
        "nerd" | "nerd-pills" => (
            "nerd",
            &[
                ("theme", "antigravity"),
                ("style", "capsules"),
                ("bar", "line"),
                ("icons", "nerd"),
                ("anim", "subtle"),
                ("spinner", "braille"),
            ],
        ),
        "compact" => (
            "compact",
            &[
                ("theme", "auto"),
                ("style", "compact"),
                ("bar", "line"),
                ("icons", "unicode"),
                ("anim", "subtle"),
                ("spinner", "braille"),
            ],
        ),
        "ascii" => (
            "ascii",
            &[
                ("theme", "ansi16"),
                ("style", "ascii"),
                ("bar", "blocks"),
                ("icons", "none"),
                ("anim", "off"),
                ("spinner", "ascii"),
            ],
        ),
        "" => {
            return Err(format!(
                "--preset requires a name (valid: {})",
                PRESET_NAMES.join(", ")
            ));
        }
        _ => {
            return Err(format!(
                "unknown preset '{}' (valid: {})",
                name.trim(),
                PRESET_NAMES.join(", ")
            ));
        }
    };

    let pairs = raw
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    Ok((canonical, pairs))
}

/// Parses process CLI arguments and resolves configuration with full precedence.
pub fn parse_args_from_env() -> CliAction {
    let args: Vec<String> = env::args().skip(1).collect();
    let env_overrides = EnvOverrides::from_env();
    parse_args_with_env(&args, &env_overrides)
}

/// Parses CLI arguments using the provided environment overrides.
pub fn parse_args_with_env(args: &[String], env_overrides: &EnvOverrides) -> CliAction {
    let mut cli = CliOverrides::default();
    let mut preview = false;
    let mut live = false;
    let mut doctor = false;
    let mut print_config = false;
    let mut preset: Option<String> = None;
    let mut set_pairs: Vec<(String, String)> = Vec::new();
    let mut has_set = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            "--list-themes" => return CliAction::ListThemes,
            "--preview" => preview = true,
            "--live" => {
                preview = true;
                live = true;
            }
            "--doctor" => doctor = true,
            "--print-config" => print_config = true,
            "--preset" => {
                if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) {
                    preset = Some(val.clone());
                    i += 1;
                } else {
                    preset = Some(String::new());
                }
            }
            "--set" => {
                has_set = true;
                while i + 1 < args.len() {
                    let next = args[i + 1].as_str();
                    if next.starts_with('-') {
                        break;
                    }
                    if let Some((k, v)) = next.split_once('=') {
                        if !k.trim().is_empty() {
                            set_pairs.push((k.trim().to_string(), v.to_string()));
                        } else {
                            set_pairs.push((String::new(), next.to_string()));
                        }
                    } else {
                        set_pairs.push((String::new(), next.to_string()));
                    }
                    i += 1;
                }
            }
            "--theme" => {
                if let Some(val) = args.get(i + 1) {
                    cli.theme = Some(val.clone());
                    i += 1;
                }
            }
            "--style" => {
                if let Some(val) = args.get(i + 1) {
                    cli.style = Some(val.clone());
                    i += 1;
                }
            }
            "--layout" => {
                if let Some(val) = args.get(i + 1) {
                    cli.layout = Some(val.clone());
                    i += 1;
                }
            }
            "--bar" => {
                if let Some(val) = args.get(i + 1) {
                    cli.bar = Some(val.clone());
                    i += 1;
                }
            }
            "--icons" => {
                if let Some(val) = args.get(i + 1) {
                    cli.icons = Some(val.clone());
                    i += 1;
                }
            }
            "--anim" => {
                if let Some(val) = args.get(i + 1) {
                    cli.anim = Some(val.clone());
                    i += 1;
                }
            }
            "--spinner" => {
                if let Some(val) = args.get(i + 1) {
                    cli.spinner = Some(val.clone());
                    i += 1;
                }
            }
            "--config" => {
                if let Some(val) = args.get(i + 1) {
                    cli.config_path = Some(PathBuf::from(val));
                    i += 1;
                }
            }
            _ => {
                if let Some(val) = arg.strip_prefix("--theme=") {
                    cli.theme = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--style=") {
                    cli.style = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--layout=") {
                    cli.layout = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--bar=") {
                    cli.bar = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--icons=") {
                    cli.icons = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--anim=") {
                    cli.anim = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--spinner=") {
                    cli.spinner = Some(val.to_string());
                } else if let Some(val) = arg.strip_prefix("--config=") {
                    cli.config_path = Some(PathBuf::from(val));
                } else if let Some(val) = arg.strip_prefix("--preset=") {
                    preset = Some(val.to_string());
                } else if let Some(kv) = arg.strip_prefix("--set=") {
                    has_set = true;
                    if let Some((k, v)) = kv.split_once('=') {
                        if !k.trim().is_empty() {
                            set_pairs.push((k.trim().to_string(), v.to_string()));
                        } else {
                            set_pairs.push((String::new(), kv.to_string()));
                        }
                    } else {
                        set_pairs.push((String::new(), kv.to_string()));
                    }
                }
                // Unknown future flags are intentionally ignored so statusLine never crashes.
            }
        }
        i += 1;
    }

    if has_set {
        return CliAction::Set {
            config_path: cli.config_path,
            pairs: set_pairs,
        };
    }

    if let Some(preset_name) = preset {
        if !preview {
            return CliAction::Preset {
                config_path: cli.config_path,
                name: preset_name,
            };
        }
        match preset_pairs(&preset_name) {
            Ok((_, pairs)) => {
                for (k, v) in pairs {
                    match k.as_str() {
                        "theme" if cli.theme.is_none() => cli.theme = Some(v),
                        "style" if cli.style.is_none() => cli.style = Some(v),
                        "bar" if cli.bar.is_none() => cli.bar = Some(v),
                        "icons" if cli.icons.is_none() => cli.icons = Some(v),
                        "anim" if cli.anim.is_none() => cli.anim = Some(v),
                        "spinner" if cli.spinner.is_none() => cli.spinner = Some(v),
                        _ => {}
                    }
                }
            }
            Err(_) => {
                return CliAction::Preset {
                    config_path: cli.config_path,
                    name: preset_name,
                };
            }
        }
    }

    let config_path = cli.config_path.clone().or_else(default_config_path);
    let file_cfg = config_path
        .as_deref()
        .map(load_config_file)
        .unwrap_or_default();
    let filtered = cli.has_visual_overrides();
    let resolved = resolve_config(file_cfg, env_overrides, &cli);

    if doctor {
        CliAction::Doctor {
            config_path,
            cfg: resolved,
        }
    } else if preview {
        CliAction::Preview {
            cfg: resolved,
            filtered,
            live,
        }
    } else if print_config {
        CliAction::PrintConfig(resolved)
    } else {
        CliAction::Run(resolved)
    }
}

/// Resolves effective config with precedence: CLI > env > config file > built-in defaults.
pub fn resolve_config(
    file_cfg: ToolbarConfig,
    env_overrides: &EnvOverrides,
    cli: &CliOverrides,
) -> ToolbarConfig {
    let mut cfg = file_cfg;

    if let Some(v) = &env_overrides.theme {
        cfg.theme = v.clone();
    }
    if let Some(v) = &env_overrides.style {
        cfg.style = v.clone();
    }
    if let Some(v) = &env_overrides.layout {
        cfg.layout = v.clone();
    }
    if let Some(v) = &env_overrides.bar {
        cfg.bar = v.clone();
    }
    if let Some(v) = &env_overrides.icons {
        cfg.icons = v.clone();
    }
    if let Some(v) = &env_overrides.anim {
        cfg.anim = v.clone();
    }
    if let Some(v) = &env_overrides.spinner {
        cfg.spinner = v.clone();
    }

    if let Some(v) = &cli.theme {
        cfg.theme = v.clone();
    }
    if let Some(v) = &cli.style {
        cfg.style = v.clone();
    }
    if let Some(v) = &cli.layout {
        cfg.layout = v.clone();
    }
    if let Some(v) = &cli.bar {
        cfg.bar = v.clone();
    }
    if let Some(v) = &cli.icons {
        cfg.icons = v.clone();
    }
    if let Some(v) = &cli.anim {
        cfg.anim = v.clone();
    }
    if let Some(v) = &cli.spinner {
        cfg.spinner = v.clone();
    }

    cfg.no_color = env_overrides.no_color;
    cfg.sanitize()
}

/// Returns the default config path: `$XDG_CONFIG_HOME/agy-toolbar/config.json` or `~/.config/agy-toolbar/config.json`.
pub fn default_config_path() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("agy-toolbar").join("config.json"));
    }
    env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("agy-toolbar")
            .join("config.json")
    })
}

/// Loads `config.json`, falling back to defaults if the file is missing or malformed.
pub fn load_config_file(path: &Path) -> ToolbarConfig {
    let Ok(contents) = fs::read_to_string(path) else {
        return ToolbarConfig::default();
    };
    if contents.trim().is_empty() {
        return ToolbarConfig::default();
    }
    serde_json::from_str::<ToolbarConfig>(&contents)
        .unwrap_or_default()
        .sanitize()
}

enum SetMutation {
    String(&'static str, String),
    Bool(&'static str, bool),
    Color(String, String),
    RemoveColor(String),
}

fn invalid_input(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

fn validate_set_pair(key: &str, value: &str) -> io::Result<SetMutation> {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return Err(invalid_input(format!(
            "invalid --set argument '{value}' (expected key=value)"
        )));
    }

    if let Some(raw_token) = trimmed_key.strip_prefix("colors.") {
        let Some(token) = theme::normalize_color_token(raw_token) else {
            return Err(invalid_input(format!(
                "unknown color token '{}' (examples: state_ready, state_work, workspace, branch, cost, healthy, warn, danger, pill_mode_bg)",
                raw_token.trim()
            )));
        };
        let v = value.trim();
        if v.is_empty()
            || matches!(
                v.to_ascii_lowercase().as_str(),
                "none" | "default" | "reset"
            )
        {
            return Ok(SetMutation::RemoveColor(token));
        }
        let Some(rgb) = Color::from_hex(v).and_then(|c| c.rgb()) else {
            return Err(invalid_input(format!(
                "invalid hex color '{v}' for colors.{token} (expected #RRGGBB, or 'none' to clear)"
            )));
        };
        return Ok(SetMutation::Color(
            token,
            format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2),
        ));
    }

    let val_lower = value.trim().to_ascii_lowercase();
    match trimmed_key {
        "theme" => {
            if !theme::is_valid_theme(&val_lower) {
                return Err(invalid_input(format!(
                    "unknown theme '{}' (valid: auto, {})",
                    value.trim(),
                    theme::THEME_NAMES.join(", ")
                )));
            }
            Ok(SetMutation::String("theme", val_lower))
        }
        "style" => {
            if !VALID_STYLES.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown style '{}' (valid: {})",
                    value.trim(),
                    VALID_STYLES.join(", ")
                )));
            }
            Ok(SetMutation::String("style", val_lower))
        }
        "layout" => {
            if !VALID_LAYOUTS.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown layout '{}' (valid: {})",
                    value.trim(),
                    VALID_LAYOUTS.join(", ")
                )));
            }
            Ok(SetMutation::String("layout", val_lower))
        }
        "bar" => {
            if !VALID_BARS.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown bar '{}' (valid: line, blocks, smooth, parallelogram, dots)",
                    value.trim()
                )));
            }
            let canonical = if val_lower == "thin" {
                "line".to_string()
            } else {
                val_lower
            };
            Ok(SetMutation::String("bar", canonical))
        }
        "icons" => {
            if !VALID_ICONS.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown icons '{}' (valid: {})",
                    value.trim(),
                    VALID_ICONS.join(", ")
                )));
            }
            Ok(SetMutation::String("icons", val_lower))
        }
        "anim" => {
            if !VALID_ANIMS.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown anim '{}' (valid: {})",
                    value.trim(),
                    VALID_ANIMS.join(", ")
                )));
            }
            Ok(SetMutation::String("anim", val_lower))
        }
        "spinner" => {
            if !VALID_SPINNERS.contains(&val_lower.as_str()) {
                return Err(invalid_input(format!(
                    "unknown spinner '{}' (valid: {})",
                    value.trim(),
                    VALID_SPINNERS.join(", ")
                )));
            }
            Ok(SetMutation::String("spinner", val_lower))
        }
        "urgent_blink" => {
            let parsed = match val_lower.as_str() {
                "true" | "1" | "yes" | "on" => true,
                "false" | "0" | "no" | "off" => false,
                _ => {
                    return Err(invalid_input(format!(
                        "invalid boolean '{}' for urgent_blink (expected true or false)",
                        value.trim()
                    )));
                }
            };
            Ok(SetMutation::Bool("urgent_blink", parsed))
        }
        _ => Err(invalid_input(format!(
            "unknown config key '{trimmed_key}' (valid: theme, style, layout, bar, icons, anim, spinner, urgent_blink, colors.<token>)"
        ))),
    }
}

/// Inspects `config.json` for `--doctor`, returning `Ok(None)` when absent, `Ok(Some(warnings))` when valid JSON, or `Err` on unreadable/malformed JSON.
pub fn inspect_config_file(path: &Path) -> Result<Option<Vec<String>>, String> {
    let contents = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("failed to read {}: {err}", path.display())),
    };
    if contents.trim().is_empty() {
        return Ok(Some(Vec::new()));
    }
    let raw: ToolbarConfig = serde_json::from_str(&contents)
        .map_err(|e| format!("malformed JSON in {}: {e}", path.display()))?;

    let mut warnings = Vec::new();
    if !raw.theme.trim().is_empty() && !theme::is_valid_theme(&raw.theme) {
        warnings.push(format!(
            "unknown theme '{}' (falling back to auto)",
            raw.theme
        ));
    }
    if !VALID_STYLES.contains(&raw.style.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown style '{}' (falling back to {DEFAULT_STYLE})",
            raw.style
        ));
    }
    if !VALID_LAYOUTS.contains(&raw.layout.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown layout '{}' (falling back to {DEFAULT_LAYOUT})",
            raw.layout
        ));
    }
    if !VALID_BARS.contains(&raw.bar.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown bar '{}' (falling back to {DEFAULT_BAR})",
            raw.bar
        ));
    }
    if !VALID_ICONS.contains(&raw.icons.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown icons '{}' (falling back to {DEFAULT_ICONS})",
            raw.icons
        ));
    }
    if !VALID_ANIMS.contains(&raw.anim.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown anim '{}' (falling back to {DEFAULT_ANIM})",
            raw.anim
        ));
    }
    if !VALID_SPINNERS.contains(&raw.spinner.trim().to_ascii_lowercase().as_str()) {
        warnings.push(format!(
            "unknown spinner '{}' (falling back to {DEFAULT_SPINNER})",
            raw.spinner
        ));
    }
    for (k, v) in &raw.colors {
        if theme::normalize_color_token(k).is_none() {
            warnings.push(format!("unknown color token 'colors.{k}' (ignored)"));
        } else if Color::from_hex(v).is_none() {
            warnings.push(format!(
                "invalid hex color '{v}' for 'colors.{k}' (ignored)"
            ));
        }
    }
    Ok(Some(warnings))
}

/// Validates all pairs first, then updates `config.json` atomically via temp file + rename while preserving unrelated keys.
pub fn apply_set(path: &Path, pairs: &[(String, String)]) -> io::Result<()> {
    let mut mutations = Vec::with_capacity(pairs.len());
    for (key, value) in pairs {
        mutations.push(validate_set_pair(key, value)?);
    }

    let mut map: Map<String, Value> = match fs::read_to_string(path) {
        Ok(contents) => match serde_json::from_str::<Value>(&contents) {
            Ok(Value::Object(existing)) => existing,
            _ => Map::new(),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(err) => return Err(err),
    };

    for mutation in mutations {
        match mutation {
            SetMutation::String(key, val) => {
                map.insert(key.to_string(), Value::String(val));
            }
            SetMutation::Bool(key, val) => {
                map.insert(key.to_string(), Value::Bool(val));
            }
            SetMutation::Color(token, hex) => {
                let colors_entry = map
                    .entry("colors".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if !colors_entry.is_object() {
                    *colors_entry = Value::Object(Map::new());
                }
                if let Value::Object(colors_map) = colors_entry {
                    colors_map.insert(token, Value::String(hex));
                }
            }
            SetMutation::RemoveColor(token) => {
                if let Some(Value::Object(colors_map)) = map.get_mut("colors") {
                    colors_map.remove(&token);
                }
            }
        }
    }

    let serialized = serde_json::to_string_pretty(&Value::Object(map))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    write_atomic(path, format!("{serialized}\n").as_bytes())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));

    let write_res = (|| -> io::Result<()> {
        let mut tmp_file = File::create(&tmp_path)?;
        tmp_file.write_all(bytes)?;
        tmp_file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

/// Returns concise CLI usage text.
pub fn usage_text() -> &'static str {
    "\
agy-toolbar — custom status bar for Antigravity CLI (agy)

USAGE:
  agy-toolbar [OPTIONS] < status.json
  agy-toolbar --set <key>=<value>...
  agy-toolbar --preset <default|nerd|compact|ascii>
  agy-toolbar --preview [--live] [OPTIONS]
  agy-toolbar --doctor

OPTIONS:
  --theme <name>       Color theme (default: auto -> antigravity / ansi16)
  --style <name>       Layout style: minimal, capsules, ascii, compact
  --layout <name>      Segment alignment: left (default), split (right-align secondary telemetry)
  --bar <name>         Bar style: line, blocks, smooth, parallelogram, dots
  --icons <name>       Icon mode: none, unicode, nerd
  --anim <name>        Animation mode: off, subtle, full
  --spinner <name>     Spinner style: braille, orbit, pulse, wave, ascii
  --config <path>      Path to config.json
  --preset <name>      Apply curated preset: default, nerd, compact, ascii
  --set <k=v>...       Validate & atomically update config.json with live preview
  --preview            Preview effective config (add flags to filter, or --live to animate)
  --live               Animate effective config in-place (implies --preview)
  --doctor             Diagnose terminal truecolor, font glyphs, config, and agy hook
  --list-themes        List available built-in themes
  --print-config       Print resolved effective configuration as JSON
  -h, --help           Show this help message
  -V, --version        Show version information

ENV:
  AGY_TOOLBAR_THEME, AGY_TOOLBAR_STYLE, AGY_TOOLBAR_LAYOUT, AGY_TOOLBAR_BAR,
  AGY_TOOLBAR_ICONS, AGY_TOOLBAR_ANIM, AGY_TOOLBAR_SPINNER, NO_COLOR
"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        env::temp_dir()
            .join(format!(
                "agy-toolbar-test-{label}-{}-{nanos}-{seq}",
                std::process::id()
            ))
            .join("config.json")
    }

    fn cleanup_parent(path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn precedence_cli_over_env_over_file_over_default() {
        let file_cfg = ToolbarConfig {
            theme: "file-theme".to_string(),
            style: "capsules".to_string(),
            bar: "smooth".to_string(),
            icons: "unicode".to_string(),
            spinner: "wave".to_string(),
            ..ToolbarConfig::default()
        };

        let env_cfg = EnvOverrides {
            theme: Some("env-theme".to_string()),
            style: Some("ascii".to_string()),
            layout: Some("split".to_string()),
            bar: Some("parallelogram".to_string()),
            icons: None,
            anim: None,
            spinner: Some("orbit".to_string()),
            no_color: true,
        };

        let cli = CliOverrides {
            theme: Some("cli-theme".to_string()),
            style: Some("compact".to_string()),
            layout: None,
            bar: None,
            icons: None,
            anim: None,
            spinner: None,
            config_path: None,
        };

        let resolved = resolve_config(file_cfg, &env_cfg, &cli);
        assert_eq!(resolved.theme, "cli-theme");
        assert_eq!(resolved.style, "compact");
        assert_eq!(resolved.layout, "split");
        assert_eq!(resolved.bar, "parallelogram");
        assert_eq!(resolved.icons, "unicode");
        assert_eq!(resolved.anim, DEFAULT_ANIM);
        assert_eq!(resolved.spinner, "orbit");
        assert!(resolved.urgent_blink);
        assert!(resolved.no_color);
    }

    #[test]
    fn parse_args_supports_space_and_equals_forms_and_ignores_unknown() {
        let args: Vec<String> = vec![
            "--theme",
            "tokyo-night",
            "--style=capsules",
            "--layout=split",
            "--bar",
            "parallelogram",
            "--icons=nerd",
            "--anim=full",
            "--spinner=orbit",
            "--future-flag",
            "--future-kv=123",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let action = parse_args_with_env(&args, &EnvOverrides::default());
        match action {
            CliAction::Run(cfg) => {
                assert_eq!(cfg.theme, "tokyo-night");
                assert_eq!(cfg.style, "capsules");
                assert_eq!(cfg.layout, "split");
                assert_eq!(cfg.bar, "parallelogram");
                assert_eq!(cfg.icons, "nerd");
                assert_eq!(cfg.anim, "full");
                assert_eq!(cfg.spinner, "orbit");
            }
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn parse_args_handles_utility_flags() {
        assert_eq!(
            parse_args_with_env(&["--help".into()], &EnvOverrides::default()),
            CliAction::Help
        );
        assert_eq!(
            parse_args_with_env(&["-h".into()], &EnvOverrides::default()),
            CliAction::Help
        );
        assert_eq!(
            parse_args_with_env(&["--version".into()], &EnvOverrides::default()),
            CliAction::Version
        );
        assert_eq!(
            parse_args_with_env(&["-V".into()], &EnvOverrides::default()),
            CliAction::Version
        );
        match parse_args_with_env(&["--preview".into()], &EnvOverrides::default()) {
            CliAction::Preview { filtered, live, .. } => {
                assert!(!filtered);
                assert!(!live);
            }
            other => panic!("expected Preview, got {other:?}"),
        }
        match parse_args_with_env(
            &[
                "--preview".into(),
                "--live".into(),
                "--theme".into(),
                "nord".into(),
                "--icons=nerd".into(),
            ],
            &EnvOverrides::default(),
        ) {
            CliAction::Preview {
                cfg,
                filtered,
                live,
            } => {
                assert!(filtered);
                assert!(live);
                assert_eq!(cfg.theme, "nord");
                assert_eq!(cfg.icons, "nerd");
            }
            other => panic!("expected filtered live Preview, got {other:?}"),
        }
        match parse_args_with_env(
            &["--preview".into(), "--preset".into(), "nerd".into()],
            &EnvOverrides::default(),
        ) {
            CliAction::Preview {
                cfg,
                filtered,
                live,
            } => {
                assert!(filtered);
                assert!(!live);
                assert_eq!(cfg.style, "capsules");
                assert_eq!(cfg.icons, "nerd");
            }
            other => panic!("expected preset Preview, got {other:?}"),
        }
        assert!(matches!(
            parse_args_with_env(&["--doctor".into()], &EnvOverrides::default()),
            CliAction::Doctor { .. }
        ));
        assert_eq!(
            parse_args_with_env(
                &["--preset".into(), "compact".into()],
                &EnvOverrides::default()
            ),
            CliAction::Preset {
                config_path: None,
                name: "compact".into()
            }
        );
        assert_eq!(
            parse_args_with_env(&["--list-themes".into()], &EnvOverrides::default()),
            CliAction::ListThemes
        );

        let print_action =
            parse_args_with_env(&["--print-config".into()], &EnvOverrides::default());
        assert!(matches!(print_action, CliAction::PrintConfig(_)));

        let set_args: Vec<String> = vec![
            "--config",
            "/tmp/custom.json",
            "--set",
            "theme=dracula",
            "bar=dots",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        match parse_args_with_env(&set_args, &EnvOverrides::default()) {
            CliAction::Set { config_path, pairs } => {
                assert_eq!(config_path, Some(PathBuf::from("/tmp/custom.json")));
                assert_eq!(
                    pairs,
                    vec![
                        ("theme".to_string(), "dracula".to_string()),
                        ("bar".to_string(), "dots".to_string()),
                    ]
                );
            }
            other => panic!("expected Set, got {other:?}"),
        }
    }

    #[test]
    fn invalid_json_falls_back_to_defaults() {
        let path = unique_temp_path("invalid-json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not valid json !!!").unwrap();

        let cfg = load_config_file(&path);
        assert_eq!(cfg, ToolbarConfig::default());

        cleanup_parent(&path);
    }

    #[test]
    fn unknown_enum_values_fall_back_to_defaults() {
        let path = unique_temp_path("unknown-values");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{
                "theme": "   ",
                "style": "nonsense",
                "bar": "wavy",
                "icons": "emoji-max",
                "anim": "disco",
                "spinner": "cube"
            }"#,
        )
        .unwrap();

        let cfg = load_config_file(&path);
        assert_eq!(cfg.theme, DEFAULT_THEME);
        assert_eq!(cfg.style, DEFAULT_STYLE);
        assert_eq!(cfg.bar, DEFAULT_BAR);
        assert_eq!(cfg.icons, DEFAULT_ICONS);
        assert_eq!(cfg.anim, DEFAULT_ANIM);
        assert_eq!(cfg.spinner, DEFAULT_SPINNER);

        cleanup_parent(&path);
    }

    #[test]
    fn set_writes_atomically_and_preserves_unrelated_keys() {
        let path = unique_temp_path("atomic-set");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r##"{
                "theme": "antigravity",
                "custom_flag": true,
                "custom_obj": { "nested": 42 },
                "colors": { "state_ready": "#34d399" }
            }"##,
        )
        .unwrap();

        apply_set(
            &path,
            &[
                ("theme".to_string(), "Nord".to_string()),
                ("urgent_blink".to_string(), "false".to_string()),
                ("colors.workspace".to_string(), "38BDF8".to_string()),
            ],
        )
        .unwrap();

        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["theme"], "nord");
        assert_eq!(raw["urgent_blink"], false);
        assert_eq!(raw["custom_flag"], true);
        assert_eq!(raw["custom_obj"]["nested"], 42);
        assert_eq!(raw["colors"]["state_ready"], "#34d399");
        assert_eq!(raw["colors"]["workspace"], "#38bdf8");

        let cfg = load_config_file(&path);
        assert_eq!(cfg.theme, "nord");
        assert!(!cfg.urgent_blink);
        assert_eq!(
            cfg.colors.get("state_ready").map(String::as_str),
            Some("#34d399")
        );
        assert_eq!(
            cfg.colors.get("workspace").map(String::as_str),
            Some("#38bdf8")
        );
        assert_eq!(cfg.extra.get("custom_flag"), Some(&Value::Bool(true)));

        // Clearing a color override with `none` removes only that token.
        apply_set(&path, &[("colors.workspace".into(), "none".into())]).unwrap();
        let cfg_cleared = load_config_file(&path);
        assert!(!cfg_cleared.colors.contains_key("workspace"));
        assert_eq!(
            cfg_cleared.colors.get("state_ready").map(String::as_str),
            Some("#34d399")
        );

        cleanup_parent(&path);
    }

    #[test]
    fn set_rejects_invalid_keys_values_and_colors_without_writing() {
        let path = unique_temp_path("reject-invalid");
        assert_eq!(DEFAULT_THEME, "auto");

        for bad_pair in [
            ("them", "nord"),
            ("theme", "solarized-xyz"),
            ("style", "rounded"),
            ("layout", "center"),
            ("bar", "zigzag"),
            ("icons", "emoji"),
            ("anim", "hyper"),
            ("spinner", "fidget"),
            ("urgent_blink", "maybe"),
            ("colors.sky", "#38bdf8"),
            ("colors.workspace", "not-a-hex"),
            ("", "bareword"),
        ] {
            let res = apply_set(&path, &[(bad_pair.0.to_string(), bad_pair.1.to_string())]);
            assert!(
                res.is_err(),
                "expected error for {:?}, got Ok(())",
                bad_pair
            );
            assert!(
                !path.exists(),
                "invalid --set {:?} should not create config file",
                bad_pair
            );
        }

        // Valid presets pass strict apply_set validation cleanly.
        for preset in ["default", "clean", "nerd", "nerd-pills", "compact", "ascii"] {
            let (_, pairs) = preset_pairs(preset).expect("valid preset");
            apply_set(&path, &pairs).expect("preset pairs valid for apply_set");
        }
        assert!(preset_pairs("unknown").is_err());
        assert!(preset_pairs("").is_err());

        cleanup_parent(&path);
    }

    #[test]
    fn set_creates_missing_parent_dir_and_config_file() {
        let path = unique_temp_path("create-new");
        apply_set(
            &path,
            &[
                ("bar".to_string(), "smooth".to_string()),
                ("spinner".to_string(), "wave".to_string()),
            ],
        )
        .unwrap();

        let cfg = load_config_file(&path);
        assert_eq!(cfg.bar, "smooth");
        assert_eq!(cfg.spinner, "wave");
        assert_eq!(cfg.theme, DEFAULT_THEME);

        cleanup_parent(&path);
    }

    #[test]
    fn bar_defaults_to_line_canonicalizes_thin_and_keeps_blocks_valid() {
        assert_eq!(DEFAULT_BAR, "line");
        assert_eq!(ToolbarConfig::default().bar, "line");

        let thin_cfg = ToolbarConfig {
            bar: " Thin ".to_string(),
            ..ToolbarConfig::default()
        }
        .sanitize();
        assert_eq!(thin_cfg.bar, "line");

        let line_cfg = ToolbarConfig {
            bar: "line".to_string(),
            ..ToolbarConfig::default()
        }
        .sanitize();
        assert_eq!(line_cfg.bar, "line");

        let blocks_cfg = ToolbarConfig {
            bar: "blocks".to_string(),
            ..ToolbarConfig::default()
        }
        .sanitize();
        assert_eq!(blocks_cfg.bar, "blocks");
    }
}
