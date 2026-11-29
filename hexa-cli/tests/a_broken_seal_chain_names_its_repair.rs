//! A seal whose history skips a step can be repaired with
//! `hexa spec amend --at`, and every message that reports the state says so.
//! A test committed, edited and only then sealed lands here.
//!
//! Ids are assembled at run time: the citation checker scans source.

use std::path::Path;
use std::process::Command;

fn run(root: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hexa"))
        .args(args)
        .current_dir(root)
        .env("USER", "a-reviewer")
        .output()
        .expect("run hexa");
    (
        out.status.code().unwrap_or(-1),
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
    )
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}
fn id() -> String {
    format!("ADR-{}", "2701060000")
}
const F: &str = "tests/rule.rs";
fn version(n: u32) -> String {
    format!("#[test]\nfn doubles() {{ assert_eq!({n} * 2, {n} * 2); }}\n")
}

/// The test is committed (version 1), edited and committed (version 2), and
/// sealed after that. Returns the commit of version 2 and what `seal` said.
fn sealed_after_an_edit() -> (tempfile::TempDir, String, String) {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    let f = id();
    for sub in ["docs/adrs", "docs/specs", "tests"] {
        std::fs::create_dir_all(r.join(sub)).unwrap();
    }
    std::fs::write(
        r.join("docs/adrs").join(format!("{f}-a-decision.md")),
        format!("---\nid: {f}\nstatus: accepted\ndate: 2027-01-01\n---\n# {f}: A decision\n\n**Status:** Accepted\n\n## Decision\n\n1. **It doubles.**\n\n## References\n\nnone\n"),
    )
    .unwrap();
    std::fs::write(r.join("Cargo.toml"), "[package]\nname = \"fx\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").unwrap();
    git(r, &["init", "-q"]);
    let mut commits = Vec::new();
    for n in 1..=2 {
        std::fs::write(r.join(F), version(n)).unwrap();
        git(r, &["add", "-A"]);
        git(r, &["commit", "-qm", &format!("test v{n}")]);
        commits.push(git(r, &["rev-parse", "HEAD"]));
    }
    let s = |sid: &str, kind: &str| {
        format!("{{\"id\":\"{sid}\",\"decision\":[\"§1\"],\"kind\":\"{kind}\",\"description\":\"d\",\"given\":\"g\",\"when\":\"w\",\"then\":\"t\",\"test\":\"{F}::doubles\"}}")
    };
    std::fs::write(
        r.join("docs/specs").join(format!("{f}.json")),
        format!("{{\"adr\":\"{f}\",\"feature\":\"f\",\"specs\":[{},{}]}}", s("S1", "example"), s("S2", "negative")),
    )
    .unwrap();
    git(r, &["add", "docs"]);
    git(r, &["commit", "-qm", "the spec"]);
    assert_eq!(run(r, &["spec", "accept", &f, "--by", "a reviewer"]).0, 0);
    let (code, sealing) = run(r, &["spec", "seal", &f]);
    assert_eq!(code, 0, "{sealing}");
    git(r, &["add", "docs"]);
    git(r, &["commit", "-qm", "sealed at v2"]);
    let v2 = commits.pop().unwrap();
    (d, v2, sealing)
}

const REPAIR: &str = "spec amend";
fn names_repair(out: &str) -> bool {
    out.contains(REPAIR) && out.contains("--at")
}

#[test]
fn seal_that_will_not_verify_names_the_repair() {
    let (_d, _v2, sealing) = sealed_after_an_edit();
    assert!(names_repair(&sealing), "seal warns and names the repair:\n{sealing}");
}

#[test]
fn verify_and_amend_name_the_repair_and_it_works() {
    let (d, v2, _) = sealed_after_an_edit();
    let r = d.path();
    let f = id();
    let (code, before) = run(r, &["spec", "verify", &f]);
    assert_ne!(code, 0);
    assert!(before.contains("seal rewritten"), "{before}");
    assert!(names_repair(&before), "verify names the repair:\n{before}");

    let (code, plain) = run(r, &["spec", "amend", &f, "--file", F, "--reason", "x"]);
    assert_ne!(code, 0);
    assert!(plain.contains("nothing to amend") && names_repair(&plain), "a broken chain is not 'nothing to amend' alone:\n{plain}");

    let args = ["spec", "amend", &f, "--file", F, "--reason", "edited before it was sealed", "--at", &v2];
    let (code, shown) = run(r, &args);
    assert_eq!(code, 0, "{shown}");
    let digest = shown.split("--confirm ").nth(1).and_then(|t| t.split_whitespace().next()).expect("a digest").to_string();
    let mut confirm = args.to_vec();
    confirm.extend(["--confirm", digest.as_str()]);
    let (code, done) = run(r, &confirm);
    assert_eq!(code, 0, "{done}");
    let (_, after) = run(r, &["spec", "verify", &f]);
    assert!(!after.contains("seal rewritten") && !after.contains("seal broken"), "repaired:\n{after}");
}

#[test]
fn a_chain_broken_by_a_later_amendment_names_the_repair() {
    let (d, _v2, _) = sealed_after_an_edit();
    let r = d.path();
    let f = id();
    std::fs::write(r.join(F), version(3)).unwrap();
    let args = ["spec", "amend", &f, "--file", F, "--reason", "later edit"];
    let (_, shown) = run(r, &args);
    let digest = shown.split("--confirm ").nth(1).and_then(|t| t.split_whitespace().next()).expect("a digest").to_string();
    let mut confirm = args.to_vec();
    confirm.extend(["--confirm", digest.as_str()]);
    assert_eq!(run(r, &confirm).0, 0);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-qm", "v3, amended"]);
    let (_, out) = run(r, &["spec", "verify", &f]);
    assert!(out.contains("does not continue the chain") && names_repair(&out), "{out}");
}

#[test]
fn an_edited_sealed_test_is_not_offered_the_history_repair() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    // A seal whose chain holds: sealed at the only committed version.
    let f = id();
    for sub in ["docs/adrs", "docs/specs", "tests"] {
        std::fs::create_dir_all(r.join(sub)).unwrap();
    }
    std::fs::write(
        r.join("docs/adrs").join(format!("{f}-a-decision.md")),
        format!("---\nid: {f}\nstatus: accepted\ndate: 2027-01-01\n---\n# {f}: A decision\n\n**Status:** Accepted\n\n## Decision\n\n1. **It doubles.**\n\n## References\n\nnone\n"),
    )
    .unwrap();
    std::fs::write(r.join("Cargo.toml"), "[package]\nname = \"fx\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").unwrap();
    git(r, &["init", "-q"]);
    std::fs::write(r.join(F), version(1)).unwrap();
    git(r, &["add", "-A"]);
    git(r, &["commit", "-qm", "test v1"]);
    let s = |sid: &str, kind: &str| {
        format!("{{\"id\":\"{sid}\",\"decision\":[\"§1\"],\"kind\":\"{kind}\",\"description\":\"d\",\"given\":\"g\",\"when\":\"w\",\"then\":\"t\",\"test\":\"{F}::doubles\"}}")
    };
    std::fs::write(
        r.join("docs/specs").join(format!("{f}.json")),
        format!("{{\"adr\":\"{f}\",\"feature\":\"f\",\"specs\":[{},{}]}}", s("S1", "example"), s("S2", "negative")),
    )
    .unwrap();
    git(r, &["add", "docs"]);
    git(r, &["commit", "-qm", "the spec"]);
    assert_eq!(run(r, &["spec", "accept", &f, "--by", "a reviewer"]).0, 0);
    let (_, sealing) = run(r, &["spec", "seal", &f]);
    assert!(!names_repair(&sealing), "a good seal warns of nothing:\n{sealing}");
    git(r, &["add", "docs"]);
    git(r, &["commit", "-qm", "sealed"]);
    std::fs::write(r.join(F), version(9)).unwrap();
    let (_, out) = run(r, &["spec", "verify", &f]);
    assert!(out.contains("changed since sealing") && !out.contains("--at"), "{out}");
}

/// The record is moved by hand after sealing, to a weakened test that is already
/// committed. That is what "seal rewritten" exists to catch: no repair is offered.
fn rewrite_record(r: &Path, f: &str, to: &str) {
    let path = r.join("docs/specs").join(format!("{f}.json"));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["sealed"][F] = serde_json::Value::String(to.to_string());
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
fn sha(bytes: &str) -> String {
    use std::io::Write;
    let mut c = Command::new("sha256sum").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(bytes.as_bytes()).unwrap();
    String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).split_whitespace().next().unwrap().to_string()
}

#[test]
fn a_record_moved_after_sealing_is_not_offered_the_repair() {
    for amend_first in [false, true] {
        let (d, _, _) = sealed_after_an_edit();
        let r = d.path();
        let f = id();
        if amend_first {
            // Even a properly amended file: a later hand move is not repairable.
            std::fs::write(r.join(F), version(3)).unwrap();
            let args = ["spec", "amend", &f, "--file", F, "--reason", "later"];
            let (_, shown) = run(r, &args);
            let digest = shown.split("--confirm ").nth(1).and_then(|t| t.split_whitespace().next()).unwrap().to_string();
            let mut confirm = args.to_vec();
            confirm.extend(["--confirm", digest.as_str()]);
            assert_eq!(run(r, &confirm).0, 0);
            git(r, &["add", "-A"]);
            git(r, &["commit", "-qm", "v3, amended"]);
        }
        let weak = version(7);
        std::fs::write(r.join(F), &weak).unwrap();
        git(r, &["add", "-A"]);
        git(r, &["commit", "-qm", "weaken the test"]);
        rewrite_record(r, &f, &sha(&weak));
        git(r, &["add", "-A"]);
        git(r, &["commit", "-qm", "move the record"]);
        let (code, out) = run(r, &["spec", "verify", &f]);
        assert_ne!(code, 0);
        assert!(out.contains("seal rewritten") || out.contains("does not continue the chain"), "{out}");
        assert!(!out.contains("--at"), "amend_first={amend_first}: no repair is offered for a moved record:\n{out}");
        let (_, plain) = run(r, &["spec", "amend", &f, "--file", F, "--reason", "x"]);
        assert!(plain.contains("nothing to amend") && !plain.contains("--at"), "amend_first={amend_first}:\n{plain}");
    }
}
