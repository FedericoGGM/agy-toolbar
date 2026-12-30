mod anim;
mod config;
mod doctor;
mod git;
mod payload;
mod preview;
mod render;
mod state;
mod theme;

use anim::AnimMode;
use config::CliAction;
use payload::StatusPayload;
use state::{DeltaFlash, StateInput};
use std::env;
use std::io::{self, IsTerminal, Read};
use std::path::Path;
use std::process::ExitCode;

fn print_saved_preview(path: &Path) {
    let file_cfg = config::load_config_file(path);
    let resolved = config::resolve_config(
        file_cfg,
        &config::EnvOverrides::from_env(),
        &config::CliOverrides::default(),
    );
    println!(
        "\n{}",
        render::render_with_config(
            &preview::sample_showcase_payload(),
            &resolved,
            1,
            &DeltaFlash::default(),
        )
    );
}

fn resolve_tick() -> u64 {
    env::var("AGY_TOOLBAR_TICK")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or_else(anim::current_tick)
}

fn compute_flash(payload: &StatusPayload, effective_anim: AnimMode) -> DeltaFlash {
    if effective_anim == AnimMode::Off {
        return DeltaFlash::default();
    }
    let session_id = payload
        .session_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .or(payload.conversation_id.as_deref().filter(|s| !s.is_empty()));
    let Some(sid) = session_id else {
        return DeltaFlash::default();
    };

    let completed_subagents = payload
        .subagents
        .as_deref()
        .map(|subs| {
            subs.iter()
                .filter(|s| s.status.as_deref() == Some("completed"))
                .count()
        })
        .unwrap_or(0);

    let input = StateInput {
        total_input_tokens: payload
            .context_window
            .as_ref()
            .and_then(|c| c.total_input_tokens)
            .unwrap_or(0),
        total_usd: payload
            .cost
            .as_ref()
            .and_then(|c| c.total_usd)
            .unwrap_or(0.0),
        agent_state: payload.agent_state.clone().unwrap_or_default(),
        completed_subagents,
    };

    state::update(sid, input, state::current_time_ms())
}

fn main() -> ExitCode {
    match config::parse_args_from_env() {
        CliAction::Help => {
            print!("{}", config::usage_text());
            ExitCode::SUCCESS
        }
        CliAction::Version => {
            println!("agy-toolbar {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        CliAction::Preview {
            cfg,
            filtered,
            live,
        } => {
            if live {
                if let Err(err) = preview::run_live_preview(&cfg, io::stdout().is_terminal()) {
                    eprintln!("agy-toolbar: live preview failed: {err}");
                    return ExitCode::FAILURE;
                }
            } else {
                println!("{}", preview::render_preview_with(&cfg, filtered));
            }
            ExitCode::SUCCESS
        }
        CliAction::ListThemes => {
            println!("{}", preview::list_themes());
            ExitCode::SUCCESS
        }
        CliAction::PrintConfig(cfg) => match serde_json::to_string_pretty(&cfg) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("agy-toolbar: failed to serialize config: {err}");
                ExitCode::FAILURE
            }
        },
        CliAction::Doctor { config_path, cfg } => {
            let report = doctor::run_doctor(config_path.as_deref(), &cfg);
            println!("{}", report.output);
            if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        CliAction::Set { config_path, pairs } => {
            if pairs.is_empty() {
                eprintln!("agy-toolbar: --set requires at least one key=value pair");
                return ExitCode::FAILURE;
            }
            let Some(path) = config_path.or_else(config::default_config_path) else {
                eprintln!("agy-toolbar: could not determine config path");
                return ExitCode::FAILURE;
            };
            match config::apply_set(&path, &pairs) {
                Ok(()) => {
                    println!("updated {}", path.display());
                    print_saved_preview(&path);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("agy-toolbar: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        CliAction::Preset { config_path, name } => {
            let (canonical, pairs) = match config::preset_pairs(&name) {
                Ok(res) => res,
                Err(err) => {
                    eprintln!("agy-toolbar: {err}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(path) = config_path.or_else(config::default_config_path) else {
                eprintln!("agy-toolbar: could not determine config path");
                return ExitCode::FAILURE;
            };
            match config::apply_set(&path, &pairs) {
                Ok(()) => {
                    println!("applied preset '{canonical}' -> {}", path.display());
                    print_saved_preview(&path);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("agy-toolbar: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        CliAction::Run(cfg) => {
            let term = env::var("TERM").ok();
            let effective_anim = anim::effective_mode(
                AnimMode::from_str_lossy(&cfg.anim),
                cfg.no_color,
                term.as_deref(),
            );
            let tick = resolve_tick();

            if io::stdin().is_terminal() {
                print!("{}", config::usage_text());
                println!(
                    "\nSAMPLE:\n{}",
                    render::render_with_config(
                        &preview::sample_showcase_payload(),
                        &cfg,
                        tick,
                        &DeltaFlash::default()
                    )
                );
                return ExitCode::SUCCESS;
            }

            let mut input = String::new();
            let _ = io::stdin().read_to_string(&mut input);

            let payload: StatusPayload = if input.trim().is_empty() {
                StatusPayload::default()
            } else {
                serde_json::from_str(&input).unwrap_or_default()
            };

            let flash = compute_flash(&payload, effective_anim);
            println!(
                "{}",
                render::render_with_config(&payload, &cfg, tick, &flash)
            );
            ExitCode::SUCCESS
        }
    }
}
