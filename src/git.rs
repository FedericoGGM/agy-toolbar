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

/// Detects an in-progress git operation (rebase, merge, cherry-pick, or bisect)
/// via fast existence checks inside the resolved git directory without spawning a subprocess.
pub fn git_operation(cwd: &str) -> Option<&'static str> {
    let git_dir = find_git_dir(Path::new(cwd))?;
    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        Some("REBASE")
    } else if git_dir.join("MERGE_HEAD").exists() {
        Some("MERGE")
    } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
        Some("CHERRY-PICK")
    } else if git_dir.join("BISECT_LOG").exists() {
        Some("BISECT")
    } else {
        None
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
                "agy-toolbar-git-test-{}-{}-{}",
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

        fn str_path(&self) -> &str {
            self.0.to_str().expect("utf-8 temp path")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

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

    #[test]
    fn git_operation_clean_and_non_repo() {
        let non_repo = TempDir::new("non-repo");
        assert_eq!(git_operation(non_repo.str_path()), None);

        let repo = TempDir::new("clean");
        fs::create_dir_all(repo.path().join(".git")).unwrap();
        assert_eq!(git_operation(repo.str_path()), None);
    }

    #[test]
    fn git_operation_detects_rebase_merge() {
        let repo = TempDir::new("rebase-merge");
        fs::create_dir_all(repo.path().join(".git/rebase-merge")).unwrap();
        assert_eq!(git_operation(repo.str_path()), Some("REBASE"));
    }

    #[test]
    fn git_operation_detects_rebase_apply() {
        let repo = TempDir::new("rebase-apply");
        fs::create_dir_all(repo.path().join(".git/rebase-apply")).unwrap();
        assert_eq!(git_operation(repo.str_path()), Some("REBASE"));
    }

    #[test]
    fn git_operation_detects_merge() {
        let repo = TempDir::new("merge");
        let git_dir = repo.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("MERGE_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(git_operation(repo.str_path()), Some("MERGE"));
    }

    #[test]
    fn git_operation_detects_cherry_pick() {
        let repo = TempDir::new("cherry-pick");
        let git_dir = repo.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("CHERRY_PICK_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(git_operation(repo.str_path()), Some("CHERRY-PICK"));
    }

    #[test]
    fn git_operation_detects_bisect() {
        let repo = TempDir::new("bisect");
        let git_dir = repo.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("BISECT_LOG"), "git bisect start\n").unwrap();
        assert_eq!(git_operation(repo.str_path()), Some("BISECT"));
    }

    #[test]
    fn git_operation_walks_up_parent_dirs() {
        let repo = TempDir::new("subdir");
        let git_dir = repo.path().join(".git");
        let nested = repo.path().join("a/b/c");
        fs::create_dir_all(&git_dir).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(git_dir.join("MERGE_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(git_operation(nested.to_str().unwrap()), Some("MERGE"));
    }

    #[test]
    fn git_operation_supports_worktree_git_file() {
        let root = TempDir::new("worktree");
        let worktree = root.path().join("wt");
        let real_git_dir = root.path().join("main/.git/worktrees/wt");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&real_git_dir).unwrap();
        fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", real_git_dir.display()),
        )
        .unwrap();

        assert_eq!(git_operation(worktree.to_str().unwrap()), None);

        fs::write(real_git_dir.join("CHERRY_PICK_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(
            git_operation(worktree.to_str().unwrap()),
            Some("CHERRY-PICK")
        );

        // Relative gitdir path
        let rel_worktree = root.path().join("wt-rel");
        fs::create_dir_all(&rel_worktree).unwrap();
        fs::write(
            rel_worktree.join(".git"),
            "gitdir: ../main/.git/worktrees/wt\n",
        )
        .unwrap();
        assert_eq!(
            git_operation(rel_worktree.to_str().unwrap()),
            Some("CHERRY-PICK")
        );
    }
}
