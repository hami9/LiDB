# LiDashBoard (LiDB)

**A Rust terminal dashboard and read-only diagnostics CLI for Linux.**

Use LiDB locally or over SSH to inspect CPU, memory, load, uptime, disk I/O, network interfaces and pressure. The core diagnostics do not require root, a daemon or a cloud account. When a metric is unavailable, LiDB explains why instead of reporting a misleading zero.

Choose `lidash` for the interactive dashboard, `lidash snapshot --json` for a machine-readable snapshot, or `lidash doctor` to see which collectors are available on the current host.

Official standalone precompiled binary releases with cryptographic checksums are available on [GitHub Releases](https://github.com/hami9/LiDB/releases). Native Linux x86_64 and aarch64 pass automated CI release gates; see the [compatibility matrix](docs/SUPPORT_MATRIX.md) and [packaging guide](docs/PACKAGING.md) for detailed platform evidence.

## Quick install

Install the precompiled standalone `lidash` binary on Linux with one command:

```bash
curl -fsSL https://raw.githubusercontent.com/hami9/LiDB/main/scripts/install.sh | sh
```

The script automatically detects your architecture (`x86_64` or `aarch64`), cryptographically verifies SHA-256 checksums, and installs to `/usr/local/bin` (or `~/.local/bin` if unprivileged). To uninstall cleanly, run `sh install.sh --uninstall`. See [PACKAGING.md](docs/PACKAGING.md) for manual verification steps.

## Build from source

Requirements: Linux, Git, and Rust **1.85 or newer**, including Cargo.

```bash
git clone https://github.com/hami9/LiDB.git
cd LiDB
cargo build --workspace --locked
cargo install --path apps/lidash --locked
```

Cargo downloads the locked build dependencies when they are not already cached. The installed application makes no outbound network requests. Remove it with `cargo uninstall lidash`; installation does not enable a service or modify host configuration.

## Use

```bash
lidash                         # dashboard when input/output are TTYs; text otherwise
lidash snapshot                # one text snapshot
lidash snapshot --json         # machine-readable observations
lidash doctor                  # collector capabilities and failure reasons
lidash routes --json           # routing table entries (IPv4/IPv6)
lidash interfaces --json       # network interfaces and namespace identity
lidash sockets --json          # TCP and UDP socket endpoints
lidash network --json          # unified network diagnostic report
lidash ebpf --json             # eBPF status (live loader not built yet)
lidash export --output out.json # offline diagnostic evidence bundle
lidash tui                     # explicitly request an interactive dashboard
lidash --help
lidash --version
lidash update                  # download and install the latest release
```

Use `--interval-ms` to choose a sampling interval from **250 to 60000 ms**: the default is 1000 ms for the dashboard and 250 ms for snapshot/doctor. One-shot commands collect two samples separated by that interval. The dashboard is monochrome; `--no-color` is accepted explicitly. A custom `--proc-root PATH` selects a procfs directory and labels output `fixture`; its data does not establish real-host validation. The CLI help documents where options are accepted.

The scaffold commands `status` and `capabilities` remain aliases for `snapshot` and `doctor`. Every data command exits 0 when at least one source is usable, 1 when nothing usable was collected, and 2 for bad input or a runtime error. A partially unavailable host is still inspectable; check individual reasons.

Export writes a private (`0600`) file and replaces it atomically. It refuses to replace a symlink, directory, FIFO, device, socket, or hardlinked file. The live eBPF loader is not built yet: `lidash ebpf` reports that honestly instead of showing fake events.

In the dashboard, `q`, `Esc` or `Ctrl-C` quits; `Space` pauses displayed data while collection continues; `?`/`h` shows help. Arrow keys or `j`/`k`, PageUp/PageDown and Home/End scroll the observations.

CPU utilization requires consecutive samples. Disk and interface counters are cumulative observations; the UI must label any derived rates and counter-reset gaps. Memory availability uses the kernel's `MemAvailable` field when exposed. PSI observations can be unsupported on kernels or mounts that do not expose them. `doctor` reads metadata and collector sources; it does not run connectivity probes or request privileges.

## Scope and safety

- Local host diagnostics, CLI/text/JSON output and a keyboard-operated TUI.
- Typed availability, provenance, units, collector-local monotonic timestamps and bounded collection.
- Read-only operation with no automatic remediation, packet capture, remote listener or telemetry service.
- No collection of packet bodies, credentials, process environments or command-line arguments.
- Optional deeper Linux networking and eBPF work belongs to later, separately reviewed slices.

Vendor-specific hardware, model-serving integrations and multi-node orchestration are outside the public product scope. The retained `lidb-protocol` library contains pure version-negotiation contracts; it does not provide IPC or a running service.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --all-targets
python3 scripts/check_docs.py
```

See the [Core data reference](docs/CORE.md), [architecture](docs/ARCHITECTURE.md), [packaging guide](docs/PACKAGING.md), [support matrix](docs/SUPPORT_MATRIX.md), [third-party licenses](docs/THIRD_PARTY_LICENSES.md), [product requirements](docs/PRODUCT_REQUIREMENTS.md), [roadmap](ROADMAP.md), [capability model](docs/CAPABILITY_MODEL.md), [telemetry contract](docs/OBSERVABILITY_CONTRACT.md), [test strategy](docs/TEST_STRATEGY.md) and [architecture decisions](docs/DECISIONS.md). The preserved [core contracts](docs/P0_CORE_CONTRACTS.md) and [bounded history](docs/P0_TELEMETRY_HISTORY.md) describe the existing foundation libraries.

Contributors should read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md). Parallel coding uses [isolated worktrees](.AGENTS/WORKTREES.md). [CI/CD](docs/CI_CD.md) and [branch protection](docs/BRANCH_PROTECTION.md) describe repository automation; committed rulesets require administrative activation.

LiDB is [MIT licensed](LICENSE). See [SECURITY.md](SECURITY.md) for vulnerability reporting, [GOVERNANCE.md](GOVERNANCE.md) for maintainership and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for community conduct.
