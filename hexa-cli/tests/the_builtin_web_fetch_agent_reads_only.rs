//! Claude Code's built-in `web-fetch` subagent fetches pages and has no
//! definition file. The pre-agent hook lets it run without a worktree. A
//! project or user agent of that name is judged by its own `tools`, as every
//! defined agent is (ADR-2611221646 §5).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn blocked(kind: &str, project_def: Option<&str>, home_def: Option<&str>) -> (bool, String) {
    let proj = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let p = proj.path();
    let git = |args: &[&str]| {
        let st = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@x", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(p)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(p.join("README.md"), "demo\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    git(&["checkout", "-q", "-b", "feat/work"]);
    std::fs::create_dir_all(p.join(".hexa")).unwrap();
    std::fs::write(p.join(".hexa/project.json"), r#"{"lifecycle_enforcement":"mandatory"}"#).unwrap();
    let write = |root: &Path, tools: &str| {
        let dir = root.join(".claude/agents");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fetcher.md"), format!("---\nname: web-fetch\ntools: {tools}\n---\n\nAn agent.\n")).unwrap();
    };
    if let Some(t) = project_def {
        write(p, t);
    }
    if let Some(t) = home_def {
        write(home.path(), t);
    }
    let input = serde_json::json!({"session_id":"web-fetch-test","cwd":p.to_string_lossy(),"tool_input":{"subagent_type":kind,"prompt":"read a page"}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_hexa"))
        .args(["hook", "pre-agent"])
        .current_dir(p)
        .env("HOME", home.path())
        .env("CLAUDE_PROJECT_DIR", p)
        .env_remove("HEXA_HOME")
        .env_remove("CLAUDE_TOOL_INPUT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.code() == Some(2), said)
}

#[test]
fn the_builtin_runs_without_a_worktree() {
    let (b, said) = blocked("web-fetch", None, None);
    assert!(!b && !said.contains("worktree"), "{said}");
}

#[test]
fn an_unknown_agent_is_still_blocked() {
    let (b, said) = blocked("web-fetcher", None, None);
    assert!(b, "the hook is on, and only the exact name is the built-in: {said}");
}

#[test]
fn a_project_agent_of_that_name_that_writes_is_blocked() {
    let (b, said) = blocked("web-fetch", Some("WebFetch, Bash"), None);
    assert!(b, "{said}");
}

#[test]
fn a_user_agent_of_that_name_that_writes_is_blocked() {
    let (b, said) = blocked("web-fetch", None, Some("*"));
    assert!(b, "{said}");
}

#[test]
fn a_defined_agent_of_that_name_that_only_reads_runs() {
    let (b, said) = blocked("web-fetch", Some("WebFetch"), None);
    assert!(!b, "{said}");
}
