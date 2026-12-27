//! Permanent adversarial tests: hostile inputs must fail honestly.
//!
//! These lock in the bugs found by adversarial testing so CI catches a
//! regression: special export destinations, flag-like values, swallowed
//! arguments, broken pipe masking exit codes, and stderr panics.

#![cfg(unix)]

use std::io::Read;
use std::os::unix::fs::symlink;
use std::os::unix::io::FromRawFd;
use std::process::{Command, Stdio};

fn binary(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lidash"))
        .args(args)
        .output()
        .expect("run lidash")
}

#[test]
fn export_refuses_fifo_symlink_and_hardlink() {
    let dir = std::env::temp_dir().join(format!("lidash-adv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("victim"), "precious").unwrap();
    symlink("victim", dir.join("link")).unwrap();
    std::fs::hard_link(dir.join("victim"), dir.join("hard")).unwrap();
    let fifo = dir.join("pipe");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    for name in ["link", "hard", "pipe"] {
        let path = dir.join(name);
        let out = binary(&["export", "--output", path.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(2), "{name}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("victim")).unwrap(),
        "precious"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flag_like_values_and_swallowed_args_are_rejected() {
    for args in [
        vec!["export", "--output", "--json"],
        vec!["snapshot", "--proc-root", "--json"],
        vec!["--help", "--unknown"],
        vec!["snapshot", "--version"],
        vec!["--help", "snapshot"],
    ] {
        assert_eq!(binary(&args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn broken_pipe_keeps_failure_code_and_fails_lost_export() {
    // Closed read end: every write gets EPIPE.
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc_pipe(&mut fds) }, 0);
    unsafe { libc_close(fds[0]) };
    let stdout = unsafe { std::fs::File::from_raw_fd(fds[1]) };
    let out = Command::new(env!("CARGO_BIN_EXE_lidash"))
        .args(["export", "--json"])
        .stdout(stdout)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn stderr_failure_does_not_panic() {
    if !std::path::Path::new("/dev/full").exists() {
        return;
    }
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lidash"))
        .arg("--unknown")
        .stderr(full)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn escape_in_unknown_argument_is_not_echoed_raw() {
    let out = binary(&["\u{1b}[31mred"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains('\u{1b}'), "{stderr}");
    let _ = out.stdout.as_slice().read(&mut []);
}

// Minimal libc bindings so the test needs no extra dependency.
unsafe fn libc_pipe(fds: &mut [i32; 2]) -> i32 {
    extern "C" {
        fn pipe(fds: *mut i32) -> i32;
    }
    unsafe { pipe(fds.as_mut_ptr()) }
}

unsafe fn libc_close(fd: i32) -> i32 {
    extern "C" {
        fn close(fd: i32) -> i32;
    }
    unsafe { close(fd) }
}
