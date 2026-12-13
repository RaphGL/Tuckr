#![cfg(windows)]

use std::{fs, os::windows::fs::symlink_dir, path::PathBuf, process::Command};

#[test]
fn removing_directory_link_preserves_source_contents() {
    let root = std::env::temp_dir().join(format!("tuckr-windows-remove-{}", std::process::id()));
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let source = root.join("dotfiles/Configs/app/nested");
    let target = root.join("target/nested");
    let dangling_source = root.join("dotfiles/Configs/app/dangling");
    let dangling_target = root.join("target/dangling");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(source.join("file"), "content").unwrap();
    if let Err(err) = symlink_dir(&source, &target) {
        if err.raw_os_error() == Some(1314) {
            eprintln!("Skipping: creating symlinks requires Windows developer mode or privileges");
            return;
        }
        panic!("failed to create directory symlink: {err}");
    }
    symlink_dir(root.join("missing"), &dangling_source).unwrap();
    symlink_dir(&dangling_source, &dangling_target).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_tuckr"))
        .env("TUCKR_HOME", &root)
        .env("TUCKR_TARGET", root.join("target"))
        .args(["rm", "app"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fs::symlink_metadata(&target).is_err());
    assert!(fs::symlink_metadata(&dangling_target).is_err());
    assert!(
        fs::symlink_metadata(&dangling_source)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(source.join("file")).unwrap(), "content");
}
