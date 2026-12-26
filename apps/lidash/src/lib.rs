//! Read-only host snapshots, source diagnostics, and terminal presentation.
#![forbid(unsafe_code)]

pub mod config;
pub mod output;
pub mod tui;
pub mod update;
pub mod worker;

#[cfg(all(test, target_os = "linux"))]
mod lifecycle_tests;

use config::{Command, Config};
use lidb_collect::LinuxCollector;
use std::{
    io::{self, Write},
    thread,
};

pub fn collector(config: &Config) -> LinuxCollector {
    let collector =
        LinuxCollector::new(config.proc_root.clone()).with_sys_root(config.sys_root.clone());
    if config.fixture {
        collector.with_fixture_mode()
    } else {
        collector
    }
}

pub fn execute(config: Config, mut output: impl Write) -> Result<u8, io::Error> {
    if config.command == Command::Tui {
        return execute_inner(config, output);
    }
    // Buffer first so the exit code is known before writing: a broken pipe
    // must not mask a failure code or a lost export bundle as success.
    let to_stdout_bundle = config.command == Command::Export && config.output_file.is_none();
    let mut buffer = Vec::new();
    let code = execute_inner(config, &mut buffer)?;
    match output.write_all(&buffer).and_then(|()| output.flush()) {
        Ok(()) => Ok(code),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
            if code != 0 {
                Ok(code)
            } else if to_stdout_bundle {
                Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "export bundle was not delivered: broken pipe",
                ))
            } else {
                Ok(0)
            }
        }
        Err(error) => Err(error),
    }
}

fn execute_inner(config: Config, mut output: impl Write) -> Result<u8, io::Error> {
    match config.command {
        Command::Help => {
            output.write_all(config::HELP.as_bytes())?;
        }
        Command::Update => {
            let tag = update::latest_tag()?;
            let current = format!(
                "v{}",
                option_env!("LIDB_BUILD_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
            );
            if tag == current {
                writeln!(output, "lidash {current} is already the latest")?;
            } else {
                let target = std::env::current_exe()?;
                update::install(&tag, &target)?;
                writeln!(output, "Updated lidash {current} -> {tag}")?;
            }
        }
        Command::Version => {
            writeln!(
                output,
                "lidash {}",
                option_env!("LIDB_BUILD_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
            )?;
        }
        Command::Tui => {
            tui::run(config)?;
        }
        Command::Snapshot | Command::Doctor => {
            let mut collector = collector(&config);
            let _ = collector.sample();
            thread::sleep(config.interval);
            let snapshot = collector.sample();
            if config.command == Command::Doctor {
                let report = output::DoctorReport::from_snapshot(&snapshot);
                if config.json {
                    serde_json::to_writer(&mut output, &report)?;
                    output.write_all(b"\n")?;
                } else {
                    output.write_all(report.text().as_bytes())?;
                }
                return Ok(report.exit_code());
            }
            if config.json {
                serde_json::to_writer(&mut output, &snapshot)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::snapshot_text(&snapshot).as_bytes())?;
            }
            return Ok(output::DoctorReport::from_snapshot(&snapshot).exit_code());
        }
        Command::Routes => {
            let collector = collector(&config);
            let report = collector.routes();
            if config.json {
                serde_json::to_writer(&mut output, &report)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::routes_text(&report).as_bytes())?;
            }
            // Exit 1 when nothing usable was collected, matching doctor.
            return Ok(u8::from(
                !(report.v4_status.is_available() || report.v6_status.is_available()),
            ));
        }
        Command::Interfaces => {
            let collector = collector(&config);
            let report = collector.interfaces();
            if config.json {
                serde_json::to_writer(&mut output, &report)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::interfaces_text(&report).as_bytes())?;
            }
            // Exit 1 when nothing usable was collected, matching doctor.
            return Ok(u8::from(!(report.status.is_available())));
        }
        Command::Sockets => {
            let collector = collector(&config);
            let report = collector.sockets();
            if config.json {
                serde_json::to_writer(&mut output, &report)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::sockets_text(&report).as_bytes())?;
            }
            // Exit 1 when nothing usable was collected, matching doctor.
            return Ok(u8::from(
                !(report.tcp_v4_status.is_available()
                    || report.tcp_v6_status.is_available()
                    || report.udp_v4_status.is_available()
                    || report.udp_v6_status.is_available()),
            ));
        }
        Command::Network => {
            let collector = collector(&config);
            let report = collector.network();
            if config.json {
                serde_json::to_writer(&mut output, &report)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::network_text(&report).as_bytes())?;
            }
            // Exit 1 when nothing usable was collected, matching doctor.
            return Ok(u8::from(
                !(report.interfaces_status().is_available()
                    || report.routes_status().is_available()
                    || report.sockets_status().is_available()),
            ));
        }
        Command::Ebpf => {
            let collector = collector(&config);
            let report = collector.ebpf(true);
            if config.json {
                serde_json::to_writer(&mut output, &report)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::ebpf_text(&report).as_bytes())?;
            }
            // Exit 1 when nothing usable was collected, matching doctor.
            return Ok(u8::from(!(report.status().is_available())));
        }
        Command::Export => {
            // Fail fast on a bad output path instead of after sampling.
            if let Some(ref path) = config.output_file {
                preflight_export_path(path)?;
            }
            let mut collector = collector(&config);
            let _ = collector.sample();
            thread::sleep(config.interval);
            let snapshot = collector.sample();
            let doctor = output::DoctorReport::from_snapshot(&snapshot);
            let network = collector.network();
            let network_usable = network.interfaces_status().is_available()
                || network.routes_status().is_available()
                || network.sockets_status().is_available();
            let exit_code = u8::from(doctor.exit_code() == 1 && !network_usable);
            let monotonic_ns = snapshot.monotonic_ns();
            let collection_duration_ns = snapshot
                .collection_duration_ns()
                .saturating_add(network.collection_duration_ns());
            let export = output::EvidenceExport::new(
                &snapshot,
                doctor,
                &network,
                monotonic_ns,
                collection_duration_ns,
            );

            if let Some(ref path) = config.output_file {
                let bytes = if config.json {
                    let mut bytes = serde_json::to_vec(&export)?;
                    bytes.push(b'\n');
                    bytes
                } else {
                    output::export_text(&export).into_bytes()
                };
                write_export_atomically(path, &bytes)?;
                writeln!(
                    output,
                    "Exported diagnostic evidence to {}",
                    output::escape_text(&path.display().to_string())
                )?;
            } else if config.json {
                serde_json::to_writer(&mut output, &export)?;
                output.write_all(b"\n")?;
            } else {
                output.write_all(output::export_text(&export).as_bytes())?;
            }
            return Ok(exit_code);
        }
    }
    Ok(0)
}

/// Checks the export destination before any sampling work happens.
///
/// An existing destination must be a plain regular file with a single
/// link. Anything else (symlink, FIFO, device, socket, directory, or a
/// hardlinked file) is refused: the atomic rename would otherwise
/// silently replace that special file with a regular bundle and report
/// success, which as root can destroy a device node such as /dev/null.
fn preflight_export_path(path: &std::path::Path) -> Result<(), io::Error> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "export output path is a symlink; refusing to replace it",
                ));
            }
            if file_type.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::IsADirectory,
                    "export output path is a directory",
                ));
            }
            if !file_type.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "export output path is not a regular file; refusing to replace it",
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if metadata.nlink() > 1 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "export output path is hardlinked; refusing to replace it",
                    ));
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        if !parent.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "export output directory does not exist",
            ));
        }
    }
    Ok(())
}

/// Writes the export bundle atomically: a private temp file in the same
/// directory, flushed and synced, then renamed over the destination. A
/// failure never truncates a previous bundle, and the bundle (which holds
/// socket and route metadata) is not world-readable.
fn write_export_atomically(path: &std::path::Path, bytes: &[u8]) -> Result<(), io::Error> {
    preflight_export_path(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| std::path::PathBuf::from("."), |p| p.to_path_buf());
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export".to_owned());
    // Unpredictable name + create_new: a pre-planted symlink or file in the
    // destination directory is never followed or truncated.
    let mut temp_path = parent.join(format!(".{file_name}.tmp"));
    let result = (|| -> Result<(), io::Error> {
        let mut file = None;
        for attempt in 0..16u32 {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
                ^ ((std::process::id() as u128) << 64)
                ^ (attempt as u128);
            temp_path = parent.join(format!(".{file_name}.tmp-{nonce:x}"));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&temp_path) {
                Ok(opened) => {
                    file = Some(opened);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        let mut file = file.ok_or_else(|| {
            io::Error::new(io::ErrorKind::AlreadyExists, "export temp file collision")
        })?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        // Re-check right before the rename: the destination may have been
        // swapped for a special file while sampling ran.
        preflight_export_path(path)?;
        std::fs::rename(&temp_path, path)?;
        // Sync the directory so the rename itself survives a crash.
        #[cfg(unix)]
        if let Ok(dir) = std::fs::File::open(&parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    result
}

#[cfg(test)]
mod export_tests {
    use super::*;

    #[test]
    fn export_write_is_atomic_private_and_preflighted() {
        let dir = std::env::temp_dir().join(format!("lidb-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bundle.txt");
        std::fs::write(&path, b"previous").unwrap();
        write_export_atomically(&path, b"new bundle").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new bundle");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // No temp file is left behind.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        // Bad destinations fail in preflight, before sampling.
        assert!(preflight_export_path(&dir).is_err());
        assert!(preflight_export_path(&dir.join("missing/bundle.txt")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn export_refuses_special_and_hardlinked_destinations() {
        let dir =
            std::env::temp_dir().join(format!("lidb-export-special-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Symlink: refused, link and target untouched.
        let target = dir.join("target.txt");
        std::fs::write(&target, b"target").unwrap();
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(preflight_export_path(&link).is_err());
        assert!(write_export_atomically(&link, b"bundle").is_err());
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"target");

        // Hardlinked regular file: refused, both names keep old content.
        let hard = dir.join("hard.txt");
        std::fs::write(&hard, b"original").unwrap();
        let hard_alias = dir.join("hard-alias.txt");
        std::fs::hard_link(&hard, &hard_alias).unwrap();
        assert!(preflight_export_path(&hard).is_err());
        assert!(write_export_atomically(&hard, b"bundle").is_err());
        assert_eq!(std::fs::read(&hard).unwrap(), b"original");
        assert_eq!(std::fs::read(&hard_alias).unwrap(), b"original");

        // FIFO: refused, still a FIFO afterwards.
        let fifo = dir.join("fifo");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(preflight_export_path(&fifo).is_err());
        assert!(write_export_atomically(&fifo, b"bundle").is_err());
        assert!(!std::fs::symlink_metadata(&fifo)
            .unwrap()
            .file_type()
            .is_file());

        // Unix socket: refused, still a socket afterwards.
        let socket = dir.join("socket");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(preflight_export_path(&socket).is_err());
        assert!(write_export_atomically(&socket, b"bundle").is_err());
        assert!(!std::fs::symlink_metadata(&socket)
            .unwrap()
            .file_type()
            .is_file());
        drop(listener);

        // A new file and a plain regular overwrite still work.
        let fresh = dir.join("fresh.txt");
        write_export_atomically(&fresh, b"bundle").unwrap();
        assert_eq!(std::fs::read(&fresh).unwrap(), b"bundle");
        write_export_atomically(&fresh, b"bundle v2").unwrap();
        assert_eq!(std::fs::read(&fresh).unwrap(), b"bundle v2");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
