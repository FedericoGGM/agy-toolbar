mod anim;
mod config;
mod git;
mod payload;
mod preview;
mod render;
mod state;
mod theme;

use anim::AnimMode;
use config::CliAction;
use payload::{ContextWindow, CostInfo, ModelInfo, StatusPayload, WorkspaceInfo};
use state::{DeltaFlash, StateInput};
use std::env;
use std::io::{self, IsTerminal, Read};

fn sample_payload() -> StatusPayload {
    StatusPayload {
        agent_state: Some("idle".to_string()),
        model: Some(ModelInfo {
            display_name: Some("Gemini 2.5 Pro".to_string()),
            ..Default::default()
        }),
        context_window: Some(ContextWindow {
            total_input_tokens: Some(42_000),
            total_output_tokens: Some(8_500),
            context_window_size: Some(200_000),
            used_percentage: Some(25.2),
            ..Default::default()
        }),
        cost: Some(CostInfo {
            total_usd: Some(0.18),
            ..Default::default()
        }),
        workspace: Some(WorkspaceInfo {
            current_dir: Some("/home/user/agy-toolbar".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    }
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

fn main() {
    match config::parse_args_from_env() {
        CliAction::Help => {
            print!("{}", config::usage_text());
        }
        CliAction::Version => {
            println!("agy-toolbar {}", env!("CARGO_PKG_VERSION"));
        }
        CliAction::Preview => {
            println!("{}", preview::render_preview());
        }
        CliAction::ListThemes => {
            println!("{}", preview::list_themes());
        }
        CliAction::PrintConfig(cfg) => match serde_json::to_string_pretty(&cfg) {
            Ok(json) => println!("{json}"),
            Err(err) => eprintln!("agy-toolbar: failed to serialize config: {err}"),
        },
        CliAction::Set { config_path, pairs } => {
            if pairs.is_empty() {
                eprintln!("agy-toolbar: --set requires at least one key=value pair");
                return;
            }
            let Some(path) = config_path.or_else(config::default_config_path) else {
                eprintln!("agy-toolbar: could not determine config path");
                return;
            };
            if let Err(err) = config::apply_set(&path, &pairs) {
                eprintln!("agy-toolbar: failed to update {}: {err}", path.display());
            } else {
                println!("updated {}", path.display());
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
                        &sample_payload(),
                        &cfg,
                        tick,
                        &DeltaFlash::default()
                    )
                );
                return;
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
        }
    }
}
