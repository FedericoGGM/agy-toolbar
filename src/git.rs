use std::fs;
use std::path::{Path, PathBuf};

/// Reads the current git branch (or short detached commit SHA) directly from `.git/HEAD`
/// without spawning a `git` subprocess, keeping status bar latency under a millisecond.
pub fn current_branch(start_dir: &Path) -> Option<String> {
    let git_dir = find_git_dir(start_dir)?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    parse_head(&head)
}

fn find_git_dir(start_dir: &Path) -> Option<PathBuf> {
    let mut dir = Some(start_dir);
    while let Some(current) = dir {
        let candidate = current.join(".git");
        if candidate.is_dir() {
            return Some(candidate);
        }
        if candidate.is_file() {
            // Worktree or submodule: `.git` is a file containing `gitdir: <path>`.
            if let Ok(content) = fs::read_to_string(&candidate) {
                if let Some(rel) = content.trim().strip_prefix("gitdir:") {
                    let path = PathBuf::from(rel.trim());
                    return Some(if path.is_absolute() {
                        path
                    } else {
                        current.join(path)
                    });
                }
            }
        }
        dir = current.parent();
    }
    None
}

pub fn parse_head(head_content: &str) -> Option<String> {
    let trimmed = head_content.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        return Some(branch.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("ref: ") {
        return Some(rest.rsplit('/').next().unwrap_or(rest).to_string());
    }
    // Detached HEAD: show short 7-char SHA.
    Some(trimmed.chars().take(7).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_branch_ref() {
        assert_eq!(parse_head("ref: refs/heads/main\n"), Some("main".into()));
        assert_eq!(
            parse_head("ref: refs/heads/feat/status-bar\n"),
            Some("feat/status-bar".into())
        );
    }

    #[test]
    fn parses_detached_head() {
        assert_eq!(
            parse_head("a1b2c3d4e5f678901234567890abcdef12345678\n"),
            Some("a1b2c3d".into())
        );
    }

    #[test]
    fn handles_empty_head() {
        assert_eq!(parse_head("   \n"), None);
    }
}
