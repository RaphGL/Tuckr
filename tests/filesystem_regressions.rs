#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("tuckr-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join("dotfiles/Configs")).unwrap();
        fs::create_dir_all(root.join("dotfiles/Hooks")).unwrap();
        fs::create_dir(root.join("target")).unwrap();
        Self(root)
    }
    fn command(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_tuckr"))
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", &self.0)
            .env("TUCKR_HOME", &self.0)
            .env("TUCKR_TARGET", self.0.join("target"))
            .env_remove("TUCKR_TEST_MISSING_TARGET")
            .args(args)
            .output()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn pop_preserves_unreadable_directory_on_walk_failure() {
    let f = Fixture::new("pop-unreadable");
    let directory = f.0.join("dotfiles/Configs/app/unreadable");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("file"), "content").unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o000)).unwrap();

    if fs::read_dir(&directory).is_err() {
        let output = f.command(&["pop", "--assume-yes", "app"]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(&directory.display().to_string()));
        assert!(directory.is_dir());
        assert!(!f.0.join("target/unreadable").exists());
    }

    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        fs::read_to_string(directory.join("file")).unwrap(),
        "content"
    );
}

#[test]
fn adopt_preserves_unconflicted_source_files() {
    let f = Fixture::new("adopt-mixed");
    let source = f.0.join("dotfiles/Configs/app");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("conflict"), "original").unwrap();
    fs::write(source.join("new"), "new").unwrap();
    fs::write(f.0.join("target/conflict"), "adopted").unwrap();

    let output = f.command(&["add", "--adopt", "--assume-yes", "app"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(source.join("conflict")).unwrap(),
        "adopted"
    );
    assert_eq!(fs::read_to_string(source.join("new")).unwrap(), "new");
    assert_eq!(fs::read_to_string(f.0.join("target/new")).unwrap(), "new");
}
