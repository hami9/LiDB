use std::{ffi::OsString, path::PathBuf, time::Duration};

pub const ASCII_LOGO: &str = r#"888      d8b 8888888b.                 888     888888b.                                    888
888      Y8P 888  "Y88b                888     888  "88b                                   888
888          888    888                888     888  .88P                                   888
888      888 888    888  8888b.   .d8888b  88888b.  8888888K.   .d88b.   8888b.  888d888  .d88888
888      888 888    888      "88b 88K      888 "88b 888  "Y88b d88""88b      "88b 888P"   d88" 888
888      888 888    888 .d888888 "Y8888b. 888  888 888    888 888  888 .d888888 888     888  888
888      888 888  .d88P 888  888      X88 888  888 888   d88P Y88..88P 888  888 888     Y88b 888
88888888 888 8888888P"  "Y888888  88888P' 888  888 8888888P"   "Y88P"  "Y888888 888      "Y88888"#;

pub const HELP: &str = r#"888      d8b 8888888b.                 888     888888b.                                    888
888      Y8P 888  "Y88b                888     888  "88b                                   888
888          888    888                888     888  .88P                                   888
888      888 888    888  8888b.   .d8888b  88888b.  8888888K.   .d88b.   8888b.  888d888  .d88888
888      888 888    888      "88b 88K      888 "88b 888  "Y88b d88""88b      "88b 888P"   d88" 888
888      888 888    888 .d888888 "Y8888b. 888  888 888    888 888  888 .d888888 888     888  888
888      888 888  .d88P 888  888      X88 888  888 888   d88P Y88..88P 888  888 888     Y88b 888
88888888 888 8888888P"  "Y888888  88888P' 888  888 8888888P"   "Y88P"  "Y888888 888      "Y88888

LiDashBoard — read-only Linux host monitor
Usage: lidash [snapshot|doctor|routes|interfaces|sockets|network|export|ebpf|tui|update] [OPTIONS]

Commands:
  snapshot       Print one host snapshot (alias: status)
  doctor         Report observed source capabilities (alias: capabilities)
  routes         Print routing table entries (alias: route)
  interfaces     Print network interface metadata (alias: interface, iface)
  sockets        Print TCP and UDP socket endpoints (alias: socket, sock)
  network        Print network report (alias: net)
  export         Export offline diagnostic evidence bundle (alias: bundle)
  ebpf           Print eBPF network lifecycle events (alias: bpf)
  tui            Open the keyboard-driven terminal monitor
  update         Download and install the latest release (also --update)

Options:
  --json                 JSON output; no terminal required
  --output PATH          Write export bundle to a specified file
  --ebpf                 Enable optional eBPF tracepoint probes (ebpf, tui)
  --interval-ms N        Sample interval, 250..60000 milliseconds
                         (snapshot, doctor, export, tui)
  --proc-root PATH       Read a fixture instead of /proc; output is labeled fixture
  --sys-root PATH        Read a fixture instead of /sys; output is labeled fixture
                         Giving only one root derives the other inside the
                         fixture; live /proc and /sys are never mixed in
  --no-color             Monochrome output (also the default)
  -h, --help             Print help
  -V, --version          Print version

Without a command: open TUI when stdin and stdout are terminals, otherwise snapshot.
Snapshot/doctor take two samples (default 250ms); TUI defaults to 1000ms.
TUI exits on a 5s collection timeout; quitting allows 100ms for worker cleanup.
Timeout exits 2 after terminal restoration. Snapshot/doctor reads have no deadline.
Doctor is read-only. Exit: 0 usable (possibly degraded), 1 no available metrics,
2 invalid arguments or runtime failure. Snapshot preserves unavailable states.
TUI keys: q/Esc/Ctrl-C quit, / search, c clear, Tab/1-4/Left/Right tabs, Space pause, [ ] { } history, ?/h help, Enter detail, Up/Down scroll.
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Snapshot,
    Doctor,
    Routes,
    Interfaces,
    Sockets,
    Network,
    Export,
    Ebpf,
    Tui,
    Help,
    Version,
    Update,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub command: Command,
    pub json: bool,
    pub interval: Duration,
    pub proc_root: PathBuf,
    pub sys_root: PathBuf,
    // Explicit --proc-root or --sys-root is a fixture request.
    pub fixture: bool,
    pub output_file: Option<PathBuf>,
    pub ebpf: bool,
}

impl Config {
    pub fn parse(
        args: impl IntoIterator<Item = OsString>,
        interactive: bool,
    ) -> Result<Self, String> {
        let mut args = args.into_iter();
        let mut command = None;
        let mut json = false;
        let mut interval = None;
        let mut proc_root: Option<PathBuf> = None;
        let mut sys_root: Option<PathBuf> = None;
        let mut fixture = false;
        let mut output_file: Option<PathBuf> = None;
        let mut ebpf = false;
        let mut ebpf_flag = false;
        let mut no_color = false;
        let mut special: Option<Command> = None;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("-h" | "--help" | "help") => {
                    if special.is_some() {
                        return Err("help and version cannot be combined".into());
                    }
                    special = Some(Command::Help);
                }
                Some("-V" | "--version") => {
                    if special.is_some() {
                        return Err("help and version cannot be combined".into());
                    }
                    special = Some(Command::Version);
                }
                Some("snapshot" | "status") => set_command(&mut command, Command::Snapshot)?,
                Some("doctor" | "capabilities") => set_command(&mut command, Command::Doctor)?,
                Some("routes" | "route") => set_command(&mut command, Command::Routes)?,
                Some("interfaces" | "interface" | "iface") => {
                    set_command(&mut command, Command::Interfaces)?
                }
                Some("sockets" | "socket" | "sock") => set_command(&mut command, Command::Sockets)?,
                Some("network" | "net") => set_command(&mut command, Command::Network)?,
                Some("export" | "bundle") => set_command(&mut command, Command::Export)?,
                Some("ebpf" | "bpf") => {
                    set_command(&mut command, Command::Ebpf)?;
                    ebpf = true;
                }
                Some("tui") => set_command(&mut command, Command::Tui)?,
                Some("update" | "--update" | "-update") => {
                    set_command(&mut command, Command::Update)?
                }
                Some("--json") => {
                    if json {
                        return Err("--json given twice".into());
                    }
                    json = true;
                }
                Some("--ebpf") => {
                    if ebpf_flag {
                        return Err("--ebpf given twice".into());
                    }
                    ebpf = true;
                    ebpf_flag = true;
                }
                Some("--output") => {
                    if output_file.is_some() {
                        return Err("--output given twice".into());
                    }
                    let value = args.next().ok_or("--output requires a path")?;
                    if value
                        .to_str()
                        .is_some_and(|v| v.starts_with('-') && v.len() > 1)
                    {
                        return Err("--output requires a path, not another flag".into());
                    }
                    let path: PathBuf = value.into();
                    if path.as_os_str().is_empty() {
                        return Err("--output requires a nonempty path".into());
                    }
                    output_file = Some(path);
                }
                Some("--no-color") => {
                    if no_color {
                        return Err("--no-color given twice".into());
                    }
                    no_color = true;
                }
                Some("--interval-ms") => {
                    if interval.is_some() {
                        return Err("--interval-ms given twice".into());
                    }
                    let value = args.next().ok_or("--interval-ms requires a number")?;
                    let ms: u64 = value
                        .to_str()
                        // Plain digits only: no sign, no leading zero.
                        .filter(|text| {
                            !text.is_empty()
                                && text.bytes().all(|b| b.is_ascii_digit())
                                && (text.len() == 1 || !text.starts_with('0'))
                        })
                        .and_then(|text| text.parse().ok())
                        .filter(|value| (250..=60_000).contains(value))
                        .ok_or("--interval-ms must be an integer in 250..60000")?;
                    interval = Some(Duration::from_millis(ms));
                }
                Some("--proc-root") => {
                    if proc_root.is_some() {
                        return Err("--proc-root given twice".into());
                    }
                    let value = args.next().ok_or("--proc-root requires a path")?;
                    if value
                        .to_str()
                        .is_some_and(|v| v.starts_with('-') && v.len() > 1)
                    {
                        return Err("--proc-root requires a path, not another flag".into());
                    }
                    let path: PathBuf = value.into();
                    if path.as_os_str().is_empty() {
                        return Err("--proc-root requires a nonempty path".into());
                    }
                    proc_root = Some(path);
                    fixture = true;
                }
                Some("--sys-root") => {
                    if sys_root.is_some() {
                        return Err("--sys-root given twice".into());
                    }
                    let value = args.next().ok_or("--sys-root requires a path")?;
                    if value
                        .to_str()
                        .is_some_and(|v| v.starts_with('-') && v.len() > 1)
                    {
                        return Err("--sys-root requires a path, not another flag".into());
                    }
                    let path: PathBuf = value.into();
                    if path.as_os_str().is_empty() {
                        return Err("--sys-root requires a nonempty path".into());
                    }
                    sys_root = Some(path);
                    fixture = true;
                }
                _ => {
                    return Err(format!(
                        "unknown argument: {}",
                        crate::output::escape_text(&arg.to_string_lossy())
                    ))
                }
            }
        }
        if let Some(special) = special {
            if command.is_some()
                || json
                || ebpf_flag
                || interval.is_some()
                || output_file.is_some()
                || fixture
            {
                return Err("help and version take no command or options".into());
            }
            return Ok(Self::special(special));
        }
        let command = command.unwrap_or(if interactive && !json {
            Command::Tui
        } else {
            Command::Snapshot
        });
        if command == Command::Tui && json {
            return Err(
                "--json is supported by snapshot, doctor, routes, interfaces, sockets, network, export, and ebpf; choose one of those commands"
                    .into(),
            );
        }
        // Flags a command cannot honor are rejected, never silently ignored.
        if ebpf_flag && !matches!(command, Command::Ebpf | Command::Tui) {
            return Err("--ebpf is supported only by the ebpf and tui commands".into());
        }
        if interval.is_some()
            && !matches!(
                command,
                Command::Snapshot | Command::Doctor | Command::Export | Command::Tui
            )
        {
            return Err(
                "--interval-ms is supported only by snapshot, doctor, export, and tui".into(),
            );
        }
        if command == Command::Update && (json || ebpf_flag || interval.is_some() || fixture) {
            return Err("update takes no options".into());
        }
        if output_file.is_some() && command != Command::Export {
            return Err(
                "--output is supported only by the export command; use redirection for other commands"
                    .into(),
            );
        }
        // A fixture root never mixes with live data: when only one root is
        // given, the other is derived inside the fixture (sibling layout
        // <root>/proc + <root>/sys, or nested), never from live /proc or /sys.
        let (proc_root, sys_root) = match (proc_root, sys_root) {
            (Some(proc), Some(sys)) => (proc, sys),
            (Some(proc), None) => {
                let sys = derive_sibling(&proc, "sys", "/sys");
                (proc, sys)
            }
            (None, Some(sys)) => {
                let proc = derive_sibling(&sys, "proc", "/proc");
                (proc, sys)
            }
            (None, None) => (PathBuf::from("/proc"), PathBuf::from("/sys")),
        };
        Ok(Self {
            command,
            json,
            interval: interval.unwrap_or(Duration::from_millis(if command == Command::Tui {
                1000
            } else {
                250
            })),
            proc_root,
            sys_root,
            fixture,
            output_file,
            ebpf,
        })
    }

    fn special(command: Command) -> Self {
        Self {
            command,
            json: false,
            interval: Duration::from_millis(250),
            proc_root: "/proc".into(),
            sys_root: "/sys".into(),
            fixture: false,
            output_file: None,
            ebpf: false,
        }
    }
}

/// Derives the missing fixture root inside the fixture. A candidate that
/// resolves to the live root (for example `--proc-root /proc` deriving
/// `/sys`, or a fixture symlink pointing at it) is rejected, so a fixture
/// report never silently contains live data.
fn derive_sibling(root: &std::path::Path, name: &str, live: &str) -> PathBuf {
    let candidates = [
        Some(root.join(name)),
        root.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| parent.join(name)),
    ];
    for candidate in candidates.into_iter().flatten() {
        if candidate.is_dir()
            && std::fs::canonicalize(&candidate)
                .is_ok_and(|resolved| resolved != std::path::Path::new(live))
        {
            return candidate;
        }
    }
    root.to_path_buf()
}

fn set_command(current: &mut Option<Command>, command: Command) -> Result<(), String> {
    if current.replace(command).is_some() {
        return Err("choose only one command".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], tty: bool) -> Result<Config, String> {
        Config::parse(args.iter().map(OsString::from), tty)
    }

    #[test]
    fn defaults_and_output_selection_respect_tty_and_json() {
        assert_eq!(parse(&[], true).unwrap().command, Command::Tui);
        let headless = parse(&[], false).unwrap();
        assert_eq!(headless.command, Command::Snapshot);
        assert_eq!(headless.interval, Duration::from_millis(250));
        assert_eq!(parse(&["--json"], true).unwrap().command, Command::Snapshot);
        assert_eq!(parse(&["routes"], false).unwrap().command, Command::Routes);
        assert_eq!(
            parse(&["routes", "--json"], false).unwrap().command,
            Command::Routes
        );
        assert_eq!(
            parse(&["interfaces"], false).unwrap().command,
            Command::Interfaces
        );
        assert_eq!(
            parse(&["interface"], false).unwrap().command,
            Command::Interfaces
        );
        assert_eq!(
            parse(&["iface", "--json"], false).unwrap().command,
            Command::Interfaces
        );
        assert_eq!(
            parse(&["sockets"], false).unwrap().command,
            Command::Sockets
        );
        assert_eq!(parse(&["socket"], false).unwrap().command, Command::Sockets);
        assert_eq!(
            parse(&["sock", "--json"], false).unwrap().command,
            Command::Sockets
        );
        assert_eq!(
            parse(&["network"], false).unwrap().command,
            Command::Network
        );
        assert_eq!(parse(&["net"], false).unwrap().command, Command::Network);
        assert_eq!(
            parse(&["net", "--json"], false).unwrap().command,
            Command::Network
        );
        assert_eq!(parse(&["ebpf"], false).unwrap().command, Command::Ebpf);
        assert!(parse(&["ebpf"], false).unwrap().ebpf);
        assert_eq!(
            parse(&["bpf", "--json"], false).unwrap().command,
            Command::Ebpf
        );
        assert!(parse(&["tui", "--ebpf"], true).unwrap().ebpf);
        // Flags a command cannot honor are rejected, not silently ignored.
        assert!(parse(&["snapshot", "--ebpf"], false).is_err());
        assert!(parse(&["routes", "--ebpf"], false).is_err());
        assert!(parse(&["routes", "--interval-ms", "1000"], false).is_err());
        assert!(parse(&["ebpf", "--interval-ms", "1000"], false).is_err());
        assert!(parse(&["snapshot", "--interval-ms", "1000"], false).is_ok());
        // Flag-like values are not paths; help/version take nothing else.
        assert!(parse(&["export", "--output", "--json"], false).is_err());
        assert!(parse(&["snapshot", "--proc-root", "--json"], false).is_err());
        assert!(parse(&["--help", "--unknown"], false).is_err());
        assert!(parse(&["snapshot", "--version"], false).is_err());
        assert!(parse(&["--help"], false).is_ok());
        assert!(parse(&["tui", "--json"], true).is_err());
    }

    #[test]
    fn rejects_invalid_ranges_and_ambiguous_commands() {
        for value in ["0", "249", "60001", "-1", "x"] {
            assert!(parse(&["--interval-ms", value], false).is_err());
        }
        for args in [
            &["--proc-root"][..],
            &["--interval-ms"],
            &["tui", "doctor"],
            &["--demo"],
        ] {
            assert!(parse(args, false).is_err());
        }
        let fixture = parse(&["--proc-root", "/proc", "snapshot"], false).unwrap();
        assert!(fixture.fixture);
        // One fixture root must never pull the other side from live data.
        let sys_only = parse(
            &["--sys-root", "/nonexistent-fixture/sys", "snapshot"],
            false,
        )
        .unwrap();
        assert!(sys_only.fixture);
        assert_ne!(sys_only.proc_root, PathBuf::from("/proc"));
        let proc_only = parse(
            &["--proc-root", "/nonexistent-fixture/proc", "snapshot"],
            false,
        )
        .unwrap();
        assert_ne!(proc_only.sys_root, PathBuf::from("/sys"));
        // Even pointing a fixture root at the live tree must not derive
        // the other side from live data.
        let live_proc = parse(&["--proc-root", "/proc", "snapshot"], false).unwrap();
        assert_ne!(live_proc.sys_root, PathBuf::from("/sys"));
        let live_sys = parse(&["--sys-root", "/sys", "snapshot"], false).unwrap();
        assert_ne!(live_sys.proc_root, PathBuf::from("/proc"));
        let live = parse(&["snapshot"], false).unwrap();
        assert_eq!(live.proc_root, PathBuf::from("/proc"));
        assert_eq!(live.sys_root, PathBuf::from("/sys"));
    }
}
