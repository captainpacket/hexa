//! `hexa do gate` commits under the message it is given. A blank one (a shell
//! variable that expanded to nothing) is refused before the gate runs and
//! before anything is committed.

use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@x", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_blank_message_commits_nothing_and_runs_nothing() {
    for (message, extra) in [("", None), ("  \n\t ", None), ("", Some("--expect-red")), ("", Some("--dry-run"))] {
        let d = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let r = d.path();
        git(r, &["init", "-q", "-b", "work"]);
        git(r, &["config", "user.name", "t"]);
        git(r, &["config", "user.email", "t@x"]);
        std::fs::write(r.join("a.txt"), "one\n").unwrap();
        git(r, &["add", "-A"]);
        git(r, &["commit", "-qm", "init"]);
        let head = git(r, &["rev-parse", "HEAD"]);
        std::fs::write(r.join("a.txt"), "two\n").unwrap();
        let ran = home.path().join("the-gate-ran");
        let gate = format!("touch {}", ran.display());
        let mut args = vec!["do", "gate", "--files", "a.txt", "-e", &gate, "-m", message, "--no-land"];
        args.push(match extra {
            Some(flag) => flag,
            None => "--uncounted",
        });
        let out = Command::new(env!("CARGO_BIN_EXE_hexa")).args(&args).current_dir(r).env("HOME", home.path()).output().expect("run hexa");
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success(), "{message:?} is refused:\n{said}");
        assert!(said.contains("message") && said.contains("-m"), "and says what is wrong:\n{said}");
        assert!(said.contains("\"ok\":false") && said.contains("\"field\":\"-m\""), "the last line is still the JSON result, naming -m:\n{said}");
        assert_eq!(git(r, &["rev-parse", "HEAD"]), head, "nothing committed:\n{said}");
        assert!(!ran.exists(), "the gate did not run:\n{said}");
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "two\n", "the edit is left in place");
    }
}
