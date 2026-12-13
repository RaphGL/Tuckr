#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::PathBuf,
    process::Command,
};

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
fn removing_directory_link_preserves_source_contents() {
    let f = Fixture::new("remove-directory-link");
    let source = f.0.join("dotfiles/Configs/app/nested");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("file"), "content").unwrap();
    let add = f.command(&["add", "app"]);
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );

    let remove = f.command(&["rm", "app"]);
    assert!(
        remove.status.success(),
        "{}",
        String::from_utf8_lossy(&remove.stderr)
    );
    assert!(fs::symlink_metadata(f.0.join("target/nested")).is_err());
    assert_eq!(fs::read_to_string(source.join("file")).unwrap(), "content");
}

#[test]
fn default_add_links_nested_directory_without_order_dependent_failure() {
    let f = Fixture::new("nested-links");
    let dir = f.0.join("dotfiles/Configs/app/nested/deep");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("file"), "content").unwrap();
    let output = f.command(&["add", "app"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(f.0.join("target/nested/deep/file")).unwrap(),
        "content"
    );
}

#[test]
fn reports_failed_symlink_with_both_paths_and_failure_status() {
    let f = Fixture::new("link-error");
    let group = f.0.join("dotfiles/Configs/app");
    fs::create_dir_all(&group).unwrap();
    fs::write(group.join("file"), "content").unwrap();
    fs::remove_dir(f.0.join("target")).unwrap();
    let output = f.command(&["add", "app"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains(&group.join("file").display().to_string()),
        "{stderr}"
    );
    assert!(
        stderr.contains(&f.0.join("target/file").display().to_string()),
        "{stderr}"
    );
}

#[test]
fn missing_variable_in_unrelated_group_does_not_block_status_or_remove() {
    let f = Fixture::new("missing-variable");
    let good = f.0.join("dotfiles/Configs/good");
    let bad = f.0.join("dotfiles/Configs/bad/%TUCKR_TEST_MISSING_TARGET");
    fs::create_dir_all(&good).unwrap();
    fs::create_dir_all(&bad).unwrap();
    fs::write(good.join("file"), "content").unwrap();
    fs::write(bad.join("file"), "bad").unwrap();

    let add = f.command(&["add", "good"]);
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    let status = f.command(&["status"]);
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(String::from_utf8_lossy(&status.stdout).contains("good"));
    assert!(String::from_utf8_lossy(&status.stderr).contains("TUCKR_TEST_MISSING_TARGET"));
    let remove = f.command(&["rm", "good"]);
    assert!(
        remove.status.success(),
        "{}",
        String::from_utf8_lossy(&remove.stderr)
    );
    assert!(!f.0.join("target/file").exists());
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
fn adding_conflicting_group_does_not_replace_existing_group() {
    let f = Fixture::new("group-conflict");
    for group in ["a", "b"] {
        let dir = f.0.join("dotfiles/Configs").join(group);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("shared"), group).unwrap();
    }

    let add_a = f.command(&["add", "a"]);
    assert!(
        add_a.status.success(),
        "{}",
        String::from_utf8_lossy(&add_a.stderr)
    );
    let inode = fs::symlink_metadata(f.0.join("target/shared"))
        .unwrap()
        .ino();
    let _add_b = f.command(&["add", "b"]);
    assert_eq!(
        fs::symlink_metadata(f.0.join("target/shared"))
            .unwrap()
            .ino(),
        inode
    );
    assert_eq!(fs::read_to_string(f.0.join("target/shared")).unwrap(), "a");
    assert_eq!(
        fs::read_link(f.0.join("target/shared")).unwrap(),
        f.0.join("dotfiles/Configs/a/shared")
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

#[test]
fn adding_new_file_preserves_existing_owned_symlink() {
    let f = Fixture::new("preserve-owned-link");
    let source = f.0.join("dotfiles/Configs/app/shared");
    let target = f.0.join("target/shared");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::write(source.join("old"), "old").unwrap();
    fs::write(source.join("new"), "new").unwrap();
    std::os::unix::fs::symlink(source.join("old"), target.join("old")).unwrap();
    std::os::unix::fs::symlink("missing", source.join("dangling")).unwrap();
    std::os::unix::fs::symlink(source.join("dangling"), target.join("dangling")).unwrap();
    let inode = fs::symlink_metadata(target.join("old")).unwrap().ino();
    let dangling_inode = fs::symlink_metadata(target.join("dangling")).unwrap().ino();

    let dry_run = f.command(&["--dry-run", "add", "app"]);
    assert!(
        dry_run.status.success(),
        "{}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    assert_eq!(
        fs::symlink_metadata(target.join("old")).unwrap().ino(),
        inode
    );
    assert!(!target.join("new").exists());

    let add = f.command(&["add", "app"]);
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    assert_eq!(
        fs::symlink_metadata(target.join("old")).unwrap().ino(),
        inode
    );
    assert_eq!(
        fs::symlink_metadata(target.join("dangling")).unwrap().ino(),
        dangling_inode
    );
    assert_eq!(fs::read_to_string(target.join("new")).unwrap(), "new");
}

#[test]
fn adding_group_expands_shared_directory_without_losing_existing_files() {
    let f = Fixture::new("shared-groups");
    for group in ["a", "b"] {
        for name in ["shared", "shared2"] {
            let source = f.0.join("dotfiles/Configs").join(group).join(name);
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join(group), group).unwrap();
        }
    }

    let a = f.command(&["add", "a"]);
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    for name in ["shared", "shared2"] {
        assert!(f.0.join("target").join(name).is_symlink());
    }

    let b = f.command(&["add", "b"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    for name in ["shared", "shared2"] {
        let shared = f.0.join("target").join(name);
        assert!(shared.is_dir() && !shared.is_symlink());
        assert_eq!(fs::read_to_string(shared.join("a")).unwrap(), "a");
        assert_eq!(fs::read_to_string(shared.join("b")).unwrap(), "b");
        assert_eq!(
            fs::read_to_string(f.0.join("dotfiles/Configs/a").join(name).join("a")).unwrap(),
            "a"
        );
    }
}

#[test]
fn dangling_source_link_under_deployed_directory_is_preserved() {
    let f = Fixture::new("deployed-dangling-source");
    let group = f.0.join("dotfiles/Configs/app");
    let shared = group.join("shared");
    fs::create_dir_all(&shared).unwrap();
    std::os::unix::fs::symlink("missing", shared.join("dangling")).unwrap();
    fs::write(shared.join("existing"), "existing").unwrap();
    std::os::unix::fs::symlink("existing", shared.join("valid")).unwrap();
    std::os::unix::fs::symlink(&shared, f.0.join("target/shared")).unwrap();
    fs::write(group.join("new"), "new").unwrap();

    let output = f.command(&["add", "app"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_link(shared.join("dangling")).unwrap(),
        PathBuf::from("missing")
    );
    assert_eq!(
        fs::read_to_string(f.0.join("target/shared/valid")).unwrap(),
        "existing"
    );
    assert_eq!(fs::read_to_string(f.0.join("target/new")).unwrap(), "new");
}

#[test]
fn dangling_foreign_symlink_is_not_replaced_in_real_or_dry_run() {
    let f = Fixture::new("foreign-dangling-link");
    let source = f.0.join("dotfiles/Configs/app");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("conflict"), "content").unwrap();
    fs::write(source.join("new"), "new").unwrap();
    let target = f.0.join("target/conflict");
    std::os::unix::fs::symlink("missing-foreign", &target).unwrap();
    let inode = fs::symlink_metadata(&target).unwrap().ino();

    for args in [&["--dry-run", "add", "app"][..], &["add", "app"][..]] {
        let output = f.command(args);
        assert!(!output.status.success());
        assert_eq!(fs::symlink_metadata(&target).unwrap().ino(), inode);
        assert_eq!(
            fs::read_link(&target).unwrap(),
            PathBuf::from("missing-foreign")
        );
    }
}

#[test]
fn set_observes_changes_made_by_previous_group_hook() {
    let f = Fixture::new("hook-mutation");
    for group in ["a", "b"] {
        fs::create_dir_all(f.0.join("dotfiles/Configs").join(group)).unwrap();
        fs::create_dir_all(f.0.join("dotfiles/Hooks").join(group)).unwrap();
    }
    fs::write(f.0.join("dotfiles/Configs/a/a"), "a").unwrap();
    fs::write(f.0.join("dotfiles/Configs/b/old"), "old").unwrap();
    let hook = f.0.join("dotfiles/Hooks/a/post.sh");
    fs::write(
        &hook,
        "#!/bin/sh\nprintf new > \"$TUCKR_HOME/dotfiles/Configs/b/new\"\n",
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let output = f.command(&["set", "--only-files", "a", "b"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read_to_string(f.0.join("target/new")).unwrap(), "new");
}
