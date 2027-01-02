# Changelog

All notable changes will be documented here, following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and Semantic Versioning when releases begin.

## [Unreleased]

### Added

- `lidash update` downloads the latest release, verifies its checksum, and replaces the binary.

### Added

- Permanent adversarial tests in CI: special export destinations, flag-like values, swallowed arguments, broken pipe, stderr failure, escape echo.

### Fixed

- Updated signal-hook to 0.4.7.

- TCP state 12 is reported as new_syn_recv instead of unknown.

- Interface names are limited to the kernel maximum of 15 characters.

- The interval option takes plain digits only, no sign or leading zero.

- CPU busy below 100 no longer rounds up to 100.0.

- Sizes just below the next unit promote instead of printing 1024.0.

- Ctrl and Alt key chords no longer act as plain keys in the dashboard.

- Repeated options are rejected instead of silently keeping the last value.

- A collector panic is reported at once instead of looking like a 5s timeout with stale data.

- On a too-small terminal only quit keys work; the invisible filter no longer swallows q.

- Update reports the real current version; the eBPF tab says the loader is not built yet; loopback shows up instead of unknown.

- Short MAC addresses and zero MTU are rejected; oversized device and interface lists degrade instead of failing or reading without bound.

- Docs now say plainly that the live eBPF loader is not built yet, and document exit codes and export safety for every command.

- Broken pipe no longer masks failure exit codes or lost export bundles; flag-like path values and stray arguments after --help/--version are rejected; stderr failures no longer panic.

- Export refuses to replace a symlink, FIFO, device, socket, directory, or hardlinked file instead of silently turning it into a regular bundle.

- TUI refresh interval is now the period between batch starts instead of drifting by collection time; batch age includes collection time and skipped counts reset after each take.

- Unknown arguments, error messages, and export paths escape control characters, so they cannot inject terminal escape sequences.

- Route and socket caps are shared round-robin across families/tables, so a full IPv4 table no longer drops the IPv6 default route.

- All data commands exit 1 when nothing usable was collected, matching the documented exit codes; previously only doctor and export did.

- Installer now downloads the real release archives (`lidb-v<version>-linux-<arch>.tar.gz`) with checksum verification instead of nonexistent assets that returned 404.

- `--ebpf` and `--interval-ms` are rejected by commands that cannot honor them instead of being silently ignored.

- Live eBPF no longer claims `available` with zero events: until a real loader exists it reports `unsupported` with the reason.

- Export temp files are unpredictable and never follow planted symlinks; fixture roots never derive live `/proc` or `/sys`; interfaces report unavailable when every interface was dropped.

- Export bundles are written atomically with private permissions, and a bad output path fails before sampling instead of after.

- Paused TUI now keeps collecting samples into history instead of losing them in the mailbox, and pausing before the first sample shows that sample instead of a blank screen.

- Fixture roots no longer mix with live data: giving only `--sys-root` or only `--proc-root` derives the other root inside the fixture instead of reading live `/proc` or `/sys`.

- Read IPv6 socket tables with the kernel's real `remote_address` header, report the true network-namespace inode, show bound UDP sockets as `unconnected`, and parse IPv4 route metrics at or above 2^31.
- Accept 20-octet IPoIB/InfiniBand hardware addresses, and skip one bad interface (counted in `dropped_interfaces`) instead of losing the whole interface report.

### Route report integrity

- Preserve live/fixture provenance, schema, source IDs and collector-local batch timing in route JSON; show independent source failure reasons and distinguish failed reads from observed empty tables in text.
- Preserve upstream omission counts when converting route reports; reject known context mismatch or lossy family-state collapse. Mark uncollected network tables explicitly disabled instead of available.
- Keep snapshot JSON 0.1 unchanged; document the pre-stable route API migration and remaining parser/namespace/read-deadline limits.

### Linux Core

- Add versioned host snapshots with exact counters, source timestamps, explicit availability and bounded memory.
- Preserve and integrate the existing capability, telemetry, protocol negotiation and history contracts from PRs #9 and #20.
- Add read-only Linux CPU, memory, load, uptime, network, disk and pressure collection, with CLI/JSON, doctor and a terminal dashboard.
- Focus the product on general Linux diagnostics; remove AI/vendor/cluster requirements and unused daemon scaffolding.
- Require native Linux x86_64/aarch64 Core builds, tests and CLI smoke in CI; pin Rust 1.85.0 and embed the release version in packaged binaries.

### Added
- Per-interface RX/TX error and drop counters from `/proc/net/dev`, with exact cumulative values and existing source failure states.
- English open-source architecture, product requirements and research blueprint.
- Agent collaboration contracts, phase gates, review and worklog templates.
- Security, governance, feature-capability, test and integration specifications.

> No runnable software has been released yet.

### Build and automation (unreleased)

- Added CI Gate, Linux x86_64/aarch64 checks, CodeQL and dependency-update configuration.
- Added SemVer release planner, regression tests and gated GitHub Releases with checksummed architecture-specific binaries (first published release still pending).
- Added proposed branch/tag rulesets and documented administrator activation procedure; rules are **not yet enforced** by committing them alone.

### Developer collaboration (unreleased)

- Added local multi-agent Git Worktree manager with safe create/list/remove/doctor actions for Windows and Linux.
- Added Claude Code and Antigravity-specific instruction entry points and centralized ownership rules.
- Added integration tests for isolated branches, clean removal, invalid paths and cross-platform Git operation.
