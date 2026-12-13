#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

#[test]
fn set_reports_failed_hooks_and_continues_other_groups() {
    let root = std::env::temp_dir().join(format!("tuckr-hook-status-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let repo = root.join("dotfiles");
    let target = root.join("target");
    fs::create_dir(&target).unwrap();
    for group in ["bad", "good"] {
        fs::create_dir_all(repo.join("Configs").join(group)).unwrap();
        fs::create_dir_all(repo.join("Hooks").join(group)).unwrap();
        fs::write(repo.join("Configs").join(group).join(group), group).unwrap();
    }
    let hook = repo.join("Hooks/bad/pre.sh");
    let run = |groups: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tuckr"))
            .env("HOME", &root)
            .env("XDG_CONFIG_HOME", &root)
            .env("TUCKR_HOME", &root)
            .env("TUCKR_TARGET", &target)
            .args(["set", "--only-files"])
            .args(groups)
            .output()
            .unwrap()
    };
    for script in ["#!/bin/sh\nexit 42\n", "#!/nonexistent/interpreter\n"] {
        fs::write(&hook, script).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let result = run(&["bad"]);
        assert!(!result.status.success(), "failed pre-hook returned success");
        assert!(!target.join("bad").exists());
    }
    fs::write(&hook, "#!/bin/sh\nexit 42\n").unwrap();
    let result = run(&["bad", "good"]);
    assert!(
        !result.status.success(),
        "mixed group result returned success"
    );
    assert!(!target.join("bad").exists());
    assert_eq!(fs::read_to_string(target.join("good")).unwrap(), "good");
    fs::write(&hook, "#!/bin/sh\nexit 0\n").unwrap();
    let result = run(&["bad"]);
    assert!(
        result.status.success(),
        "successful pre-hook failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read_to_string(target.join("bad")).unwrap(), "bad");
}
