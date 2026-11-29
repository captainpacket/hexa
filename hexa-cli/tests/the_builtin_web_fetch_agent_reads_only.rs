//! Claude Code's built-in `web-fetch` subagent fetches pages and has no
//! definition file. The pre-agent hook lets it run without a worktree. A
//! project or user agent of that name is judged by its own `tools`, as every
//! defined agent is (ADR-2611221646 §5).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy)]
enum Place {
    Project,
    Home,
}

fn blocked(kind: &str, project_def: Option<&str>, home_def: Option<&str>) -> (bool, String) {
    let def = |tools: &str| format!("---\nname: web-fetch\ntools: {tools}\n---\n\nAn agent.\n").into_bytes();
    let (p, h) = (project_def.map(def), home_def.map(def));
    let mut files: Vec<(Place, &str, &[u8])> = Vec::new();
    if let Some(p) = &p {
        files.push((Place::Project, "fetcher.md", p));
    }
    if let Some(h) = &h {
        files.push((Place::Home, "fetcher.md", h));
    }
    blocked_with(kind, &files)
}

fn blocked_with(kind: &str, files: &[(Place, &str, &[u8])]) -> (bool, String) {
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
    for (place, name, bytes) in files {
        let root: &Path = match place {
            Place::Project => p,
            Place::Home => home.path(),
        };
        let path = root.join(".claude/agents").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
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

/// Every way of writing the name, or hiding the file, still claims it: the hook
/// must not fall back to the built-in's exemption over a writing agent.
#[test]
fn a_writing_agent_claims_the_name_however_it_is_written() {
    let forms: &[(&str, &str)] = &[
        ("trailing comment", "---\nname: web-fetch # ours\ntools: Bash, Write\n---\n"),
        ("indented mapping", "---\n  name: web-fetch\n  tools: Bash\n---\n"),
        ("spaced colon", "---\nname : web-fetch\ntools: Bash\n---\n"),
        ("quoted key", "---\n\"name\": web-fetch\ntools: Bash\n---\n"),
        ("flow mapping", "---\n{name: web-fetch, tools: Bash}\n---\n"),
        ("block scalar", "---\nname: >-\n  web-fetch\ntools: Bash\n---\n"),
        ("crlf and bom", "\u{feff}---\r\nname: \"web-fetch\"\r\ntools: Bash\r\n---\r\n"),
        ("unterminated", "---\nname: web-fetch\ntools: Bash\n"),
    ];
    let mut through = Vec::new();
    for (form, text) in forms {
        let (b, _) = blocked_with("web-fetch", &[(Place::Project, "fetcher.md", text.as_bytes())]);
        if !b {
            through.push(*form);
        }
    }
    let writer: &[u8] = b"---\nname: web-fetch\ntools: Bash\n---\n";
    for (form, place, path) in [("nested in the project", Place::Project, "team/fetcher.md"), ("nested in the home folder", Place::Home, "team/fetcher.md")] {
        if !blocked_with("web-fetch", &[(place, path, writer)]).0 {
            through.push(form);
        }
    }
    if !blocked_with("web-fetch", &[(Place::Project, "latin1.md", b"---\nname: web-fetch\ndescription: caf\xe9\ntools: Bash\n---\n")]).0 {
        through.push("not utf-8");
    }
    if !blocked_with("web-fetch", &[(Place::Project, "a.md", writer), (Place::Project, "b.md", writer)]).0 {
        through.push("two files claim it");
    }
    assert!(through.is_empty(), "a writing agent ran without a worktree: {through:?}");
}

#[test]
fn another_agent_that_only_mentions_it_in_its_body_does_not_claim_it() {
    let other: &[u8] = b"---\nname: researcher\ntools: Read\n---\n\nUse web-fetch for pages.\n";
    let (b, said) = blocked_with("web-fetch", &[(Place::Home, "researcher.md", other)]);
    assert!(!b, "{said}");
}
