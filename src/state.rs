use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long transition flashes remain visible after the triggering event.
pub const FLASH_WINDOW_MS: u64 = 2_500;
/// Minimum token drop (from compaction) required to trigger a flash.
pub const COMPACT_DROP_THRESHOLD: u64 = 10_000;
/// Minimum USD delta required to trigger a cost pop flash (epsilon absorbs f64 rounding).
const COST_DELTA_THRESHOLD: f64 = 0.01 - 1e-9;
/// Stale session snapshot lifetime before opportunistic cleanup.
const STALE_FILE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Default)]
pub struct StateInput {
    pub total_input_tokens: u64,
    pub total_usd: f64,
    pub agent_state: String,
    pub completed_subagents: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeltaFlash {
    pub compact_delta: Option<i64>,
    pub turn_duration_ms: Option<u64>,
    pub cost_delta: Option<f64>,
    pub subagent_completed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionSnapshot {
    pub total_input_tokens: u64,
    pub total_usd: f64,
    pub agent_state: String,
    pub turn_started_ms: Option<u64>,
    pub completed_subagents: usize,
    pub updated_ms: u64,
    pub compact_delta: Option<i64>,
    pub compact_expires_ms: Option<u64>,
    pub turn_duration_ms: Option<u64>,
    pub turn_expires_ms: Option<u64>,
    pub cost_delta: Option<f64>,
    pub cost_expires_ms: Option<u64>,
    pub subagent_done_expires_ms: Option<u64>,
}

/// Returns the current wall-clock timestamp in milliseconds since the Unix epoch.
pub fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Computes a traversal-proof FNV-1a 64-bit hex digest of `session_id`.
pub fn hash_session_id(session_id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in session_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Returns the default per-user runtime directory for session delta snapshots.
pub fn default_state_dir() -> PathBuf {
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(runtime_dir).join("agy-toolbar");
    }
    let base = std::env::temp_dir();
    match std::env::var("UID").ok().filter(|v| !v.is_empty()) {
        Some(uid) => base.join(format!("agy-toolbar-{uid}")),
        None => base.join("agy-toolbar"),
    }
}

/// Updates persisted session state in the default runtime directory and returns active flashes.
pub fn update(session_id: &str, input: StateInput, now_ms: u64) -> DeltaFlash {
    let dir = default_state_dir();
    update_in_dir(&dir, session_id, input, now_ms)
}

/// Updates persisted session state in `dir` and returns active flashes.
/// Errors are silently ignored so status bar rendering never fails.
pub fn update_in_dir(dir: &Path, session_id: &str, input: StateInput, now_ms: u64) -> DeltaFlash {
    if session_id.is_empty() {
        return DeltaFlash::default();
    }

    let hash = hash_session_id(session_id);
    let path = dir.join(format!("{hash}.json"));
    let prev = read_snapshot(&path);

    let next = compute_next_snapshot(prev.as_ref(), input, now_ms);
    let flash = active_flash(&next, now_ms);

    let _ = write_snapshot_atomic(dir, &hash, &path, &next);

    // Opportunistically prune stale snapshots without scanning on every tick.
    if now_ms % 128 == 0 {
        prune_stale_files(dir, STALE_FILE_MAX_AGE);
    }

    flash
}

fn is_active_agent_state(state: &str) -> bool {
    matches!(state, "working" | "tool_use")
}

fn is_unexpired(expires_ms: Option<u64>, now_ms: u64) -> bool {
    expires_ms.is_some_and(|exp| now_ms < exp)
}

fn compute_next_snapshot(
    prev: Option<&SessionSnapshot>,
    input: StateInput,
    now_ms: u64,
) -> SessionSnapshot {
    let expires = now_ms.saturating_add(FLASH_WINDOW_MS);

    let mut next = SessionSnapshot {
        total_input_tokens: input.total_input_tokens,
        total_usd: input.total_usd,
        agent_state: input.agent_state,
        completed_subagents: input.completed_subagents,
        updated_ms: now_ms,
        ..SessionSnapshot::default()
    };

    if let Some(p) = prev {
        // Carry forward any unexpired flashes.
        if is_unexpired(p.compact_expires_ms, now_ms) {
            next.compact_delta = p.compact_delta;
            next.compact_expires_ms = p.compact_expires_ms;
        }
        if is_unexpired(p.turn_expires_ms, now_ms) {
            next.turn_duration_ms = p.turn_duration_ms;
            next.turn_expires_ms = p.turn_expires_ms;
        }
        if is_unexpired(p.cost_expires_ms, now_ms) {
            next.cost_delta = p.cost_delta;
            next.cost_expires_ms = p.cost_expires_ms;
        }
        if is_unexpired(p.subagent_done_expires_ms, now_ms) {
            next.subagent_done_expires_ms = p.subagent_done_expires_ms;
        }

        // 1. Context compaction flash.
        let token_drop = p.total_input_tokens.saturating_sub(next.total_input_tokens);
        if token_drop >= COMPACT_DROP_THRESHOLD {
            let neg = -i64::try_from(token_drop).unwrap_or(i64::MAX);
            next.compact_delta = Some(neg);
            next.compact_expires_ms = Some(expires);
        }

        // 2. Turn completion timer.
        if is_active_agent_state(&next.agent_state) {
            if let Some(started) = p.turn_started_ms {
                next.turn_started_ms = Some(started);
            } else {
                next.turn_started_ms = Some(now_ms);
                // Reset any previous turn completion flash when a new turn starts.
                next.turn_duration_ms = None;
                next.turn_expires_ms = None;
            }
        } else if next.agent_state == "idle" {
            if let Some(started) = p.turn_started_ms {
                next.turn_duration_ms = Some(now_ms.saturating_sub(started));
                next.turn_expires_ms = Some(expires);
            }
            next.turn_started_ms = None;
        } else {
            next.turn_started_ms = p.turn_started_ms;
        }

        // 3. Cost pop flash.
        let cost_diff = next.total_usd - p.total_usd;
        if cost_diff.is_finite() && cost_diff >= COST_DELTA_THRESHOLD {
            next.cost_delta = Some(cost_diff);
            next.cost_expires_ms = Some(expires);
        }

        // 4. Subagent completion pop flash.
        if next.completed_subagents > p.completed_subagents {
            next.subagent_done_expires_ms = Some(expires);
        }
    } else if is_active_agent_state(&next.agent_state) {
        next.turn_started_ms = Some(now_ms);
    }

    next
}

fn active_flash(snapshot: &SessionSnapshot, now_ms: u64) -> DeltaFlash {
    DeltaFlash {
        compact_delta: if is_unexpired(snapshot.compact_expires_ms, now_ms) {
            snapshot.compact_delta
        } else {
            None
        },
        turn_duration_ms: if is_unexpired(snapshot.turn_expires_ms, now_ms) {
            snapshot.turn_duration_ms
        } else {
            None
        },
        cost_delta: if is_unexpired(snapshot.cost_expires_ms, now_ms) {
            snapshot.cost_delta
        } else {
            None
        },
        subagent_completed: is_unexpired(snapshot.subagent_done_expires_ms, now_ms),
    }
}

fn read_snapshot(path: &Path) -> Option<SessionSnapshot> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_snapshot_atomic(
    dir: &Path,
    hash: &str,
    target: &Path,
    snapshot: &SessionSnapshot,
) -> std::io::Result<()> {
    ensure_private_dir(dir)?;
    let data = serde_json::to_vec(snapshot)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = dir.join(format!(".{hash}.{}.tmp", std::process::id()));
    if let Err(err) = fs::write(&tmp, data) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

fn prune_stale_files(dir: &Path, max_age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if now.duration_since(modified).is_ok_and(|age| age > max_age) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "agy-toolbar-state-test-{}-{}-{}",
                std::process::id(),
                label,
                id
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn input(tokens: u64, usd: f64, state: &str, completed_subagents: usize) -> StateInput {
        StateInput {
            total_input_tokens: tokens,
            total_usd: usd,
            agent_state: state.to_string(),
            completed_subagents,
        }
    }

    #[test]
    fn compaction_flash_triggers_on_10k_drop_and_ignores_small_drop() {
        let dir = TempDir::new("compact");
        let f0 = update_in_dir(dir.path(), "s1", input(50_000, 0.0, "idle", 0), 1_000);
        assert_eq!(f0, DeltaFlash::default());

        // Drop of 9,999 must not trigger.
        let f1 = update_in_dir(dir.path(), "s1", input(40_001, 0.0, "idle", 0), 1_500);
        assert_eq!(f1.compact_delta, None);

        // Drop of exactly 10,000 must trigger.
        let f2 = update_in_dir(dir.path(), "s1", input(30_001, 0.0, "idle", 0), 2_000);
        assert_eq!(f2.compact_delta, Some(-10_000));

        // Still visible before 2500ms expiry.
        let f3 = update_in_dir(dir.path(), "s1", input(30_001, 0.0, "idle", 0), 4_499);
        assert_eq!(f3.compact_delta, Some(-10_000));

        // Expired at 2500ms.
        let f4 = update_in_dir(dir.path(), "s1", input(30_001, 0.0, "idle", 0), 4_500);
        assert_eq!(f4.compact_delta, None);
    }

    #[test]
    fn turn_timer_tracks_duration_and_resets_on_new_turn() {
        let dir = TempDir::new("turn");
        let _ = update_in_dir(dir.path(), "s2", input(0, 0.0, "idle", 0), 1_000);

        // Enter working.
        let f1 = update_in_dir(dir.path(), "s2", input(0, 0.0, "working", 0), 2_000);
        assert_eq!(f1.turn_duration_ms, None);

        // Stay active through tool_use.
        let f2 = update_in_dir(dir.path(), "s2", input(0, 0.0, "tool_use", 0), 4_200);
        assert_eq!(f2.turn_duration_ms, None);

        // Return to idle -> 3500ms duration.
        let f3 = update_in_dir(dir.path(), "s2", input(0, 0.0, "idle", 0), 5_500);
        assert_eq!(f3.turn_duration_ms, Some(3_500));

        // Starting a new turn clears the previous turn completion flash.
        let f4 = update_in_dir(dir.path(), "s2", input(0, 0.0, "working", 0), 6_000);
        assert_eq!(f4.turn_duration_ms, None);
    }

    #[test]
    fn cost_flash_triggers_on_cent_increase() {
        let dir = TempDir::new("cost");
        let _ = update_in_dir(dir.path(), "s3", input(0, 0.05, "idle", 0), 1_000);

        // Increase < 0.01 ignored.
        let f1 = update_in_dir(dir.path(), "s3", input(0, 0.059, "idle", 0), 1_200);
        assert_eq!(f1.cost_delta, None);

        // Increase of 0.01 (0.059 -> 0.069) triggers.
        let f2 = update_in_dir(dir.path(), "s3", input(0, 0.069, "idle", 0), 1_500);
        let delta = f2.cost_delta.expect("expected cost_delta");
        assert!((delta - 0.01).abs() < 1e-9);

        // Expires after 2500ms.
        let f3 = update_in_dir(dir.path(), "s3", input(0, 0.069, "idle", 0), 4_000);
        assert_eq!(f3.cost_delta, None);
    }

    #[test]
    fn subagent_completion_flash_triggers_and_expires() {
        let dir = TempDir::new("subagent");
        let f0 = update_in_dir(dir.path(), "s4", input(0, 0.0, "working", 1), 1_000);
        assert!(!f0.subagent_completed);

        let f1 = update_in_dir(dir.path(), "s4", input(0, 0.0, "working", 2), 1_500);
        assert!(f1.subagent_completed);

        let f2 = update_in_dir(dir.path(), "s4", input(0, 0.0, "working", 2), 3_999);
        assert!(f2.subagent_completed);

        let f3 = update_in_dir(dir.path(), "s4", input(0, 0.0, "working", 2), 4_000);
        assert!(!f3.subagent_completed);
    }

    #[test]
    fn session_id_hash_prevents_path_traversal() {
        let malicious = "../../etc/passwd";
        let hashed = hash_session_id(malicious);
        assert_eq!(hashed.len(), 16);
        assert!(hashed.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!hashed.contains('/'));
        assert!(!hashed.contains('.'));
        assert_eq!(hashed, hash_session_id(malicious));
        assert_ne!(hashed, hash_session_id("other-session"));
    }

    #[test]
    fn unwritable_dir_falls_back_gracefully() {
        let dir = TempDir::new("unwritable");
        // Put a regular file where the state directory would be so create/write fails.
        let file_as_dir = dir.path().join("not-a-dir");
        fs::write(&file_as_dir, b"blocker").unwrap();

        let flash = update_in_dir(&file_as_dir, "s5", input(50_000, 1.0, "idle", 0), 1_000);
        assert_eq!(flash, DeltaFlash::default());
    }
}
