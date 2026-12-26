# Architecture decision records (ADR)

Decisions are **proposed** unless explicitly accepted by maintainers. Changing one requires an ADR entry with context, alternatives, tradeoffs, security effects and migration.

| ID | Status | Decision | Reason |
| --- | --- | --- | --- |
| ADR-001 | proposed | Rust userspace + C eBPF | Safe orchestration; native CO-RE integration |
| ADR-002 | proposed | Terminal-first, no web UI | Fast SSH workflows, low dependencies |
| ADR-003 | proposed | Unprivileged TUI; separate optional privileged helper | Reduce blast radius |
| ADR-004 | proposed | Read-only, metadata-only baseline | Operator trust and privacy |
| ADR-005 | proposed | Capability-gated integrations | Hardware/runtime support is highly variable |
| ADR-006 | proposed | Collector-local monotonic timestamps; no cross-domain comparability | Avoid false timeline correlations |
| ADR-007 | proposed | Default Tokio/epoll; optional later io_uring benchmark | Reduce initial complexity |
| ADR-008 | proposed | Defer external adapters; no native dynamic loading | Avoid unsafe native dynamic loading |
| ADR-009 | proposed | No automatic remediation or job scheduler | Needs separate safety and reliability validation |
| ADR-010 | proposed | MIT for project-owned code | Permissive open-source contribution and redistribution |
| ADR-011 | proposed | Semantic versioning for operator-visible interfaces | Predictable community ecosystem |
| ADR-012 | proposed | Explicit unavailable state, never numeric zero fallback | Preserve correctness |

Rust 1.85 is the selected minimum toolchain for the runnable foundation. Record native platform/toolchain evidence before claiming validation. Kernel fields are capability-detected; persistence, IPC and external adapters are deferred until an actual product need justifies a separate decision.

## Automation decisions (2026-10-08)

- **ADR-013, proposed:** Conventional Commits are the single automatic SemVer bump signal; explicit `Release-Bump:` commit footers may override. Non-feature commits default to PATCH.
- **ADR-014, proposed:** Release only after reusable CI and reproducible architecture-specific builds. Bootstrap docs-only commits must not produce a pretend binary.
- **ADR-015, proposed:** Protect `main` with a stable aggregated `CI Gate`, PR-only squash/rebase, no deletion/force-push. Ruleset activation is an administrative operation outside coding-agent authority.
- **ADR-016, proposed:** Public build archives include checksums and GitHub provenance attestations. This does not replace independent artifact verification or SBOM/license review.

## Multi-agent execution decisions (2026-10-08)

- **ADR-017, proposed:** Use real Git worktrees in an ignored `.worktrees/` folder for local agent isolation; no committed `.git` internals or copies of the repository.
- **ADR-018, proposed:** GitHub Issues + protected branch PRs are the cross-device ownership and integration control, not `git worktree` locking.
- **ADR-019, proposed:** The canonical agent policies remain `.AGENTS/` plus root `AGENTS.md`; integration shims `CLAUDE.md` and `.agents/rules/` are limited adapters.
- **ADR-020, proposed:** A single integrator owns central `.AGENTS/STATE.md`, `.AGENTS/WORKLOG.md`, shared schemas and CI while task agents edit disjoint modules.

## ADR-021 — public Linux product scope (2026-10-09)

**Status:** accepted direction under the maintainer's instruction to remove non-general-product scope and complete Core. Implementation acceptance and release approval remain separate gates.

**Context:** The repository already has typed Rust core/protocol contracts and bounded telemetry history. The earlier architecture expanded into specialized vendor hardware, runtime integrations and distributed operations before an ordinary Linux operator had a useful baseline.

**Decision:** Keep and extend the existing core. Deliver one local read-only Linux application: bounded procfs collection → typed snapshot → text/JSON and terminal UI. Focus on CPU, memory, load, uptime, disk/interface counters and optional PSI. Retain the pure `lidb-protocol` compatibility library; remove inactive daemon scope and require no helper/IPC/service for startup. Optional deeper Linux networking/eBPF remains later, explicitly scoped work. The selected userspace minimum is Rust 1.85.

**Alternatives:** A daemon-first architecture adds lifecycle/authentication cost to ordinary procfs reads. Vendor-first integration or distributed control does not serve the requested general Linux baseline. Replacing the existing typed core would discard useful tested contracts. These alternatives are not chosen for this delivery.

**Consequences:** Active product docs, roadmap and agent guidance adopt the public scope. Existing history and protocol contracts are preserved, and snapshot JSON remains pre-stable. No privileged operation, outbound runtime network request, persistent store or remote listener is introduced. Local x86_64 and pending native aarch64 evidence remain distinct; runnable code is not production or phase-exit approval.

**Migration:** The CLI presents `snapshot`, `doctor` and `tui`; legacy scaffold `status`/`capabilities` remain compatibility aliases. The internal workspace version remains pre-release. There is no published stable release to migrate, and no installed daemon service is removed by application startup. Historical task/worklog records remain intact.

## ADR-023 — bounded interactive collector lifecycle (2026-10-16)

**Status:** implemented proposal for AG-01 / issue #43, pending maintainer integration. This refines ADR-022's lifecycle policy without changing source or snapshot contracts.

**Context:** Refresh cancellation woke the interval wait, but `Worker::shutdown` unconditionally joined a synchronous sample. A blocked read could therefore retain the terminal application indefinitely. One snapshot slot and file byte limits bounded memory, not read time. An in-process completion message would not prove that thread-local/captured destructors had finished.

**Decision:** Keep one standard thread and one latest-snapshot mailbox. Acquire process-wide collector admission before spawning, release it only after an actual join or spawn failure, and permanently close admission until process exit after any shutdown timeout. Serialize cancellation, batch admission and publication through the mailbox mutex; hold no mailbox lock across source reads. A batch admitted before cancellation may finish remaining reads if resumed, but cannot publish or start another batch.

The TUI checks a fixed 5-second collection-batch deadline every event-loop iteration (normally up to 50ms input polling), including while paused and before a first sample. The refresh wait is outside that deadline. An overdue or late-completed batch is discarded and reported as `io::ErrorKind::TimedOut`, not fabricated per-source readings. The event loop also rechecks the deadline after observing a finished worker so a racing late completion retains its timeout reason.

Restore the terminal before worker cleanup on every return path. Cancellation wakes interval waiting; shutdown checks `JoinHandle::is_finished` for at most a 100ms userspace grace, joining only a finished thread. On timeout, detach the one unfinished worker, return an explicit `TimedOut`, consume its handle and cache the outcome so repeated shutdown/Drop does not repeat the wait. The CLI reports runtime failure (exit 2); callers cannot start a replacement in this process even if the detached worker later returns.

**Alternatives:** Unconditional join can hang. Releasing admission from the callback or a completion notification is premature because capture/TLS destruction may still block. Repeated detached replacement workers can exhaust resources. An async wrapper cannot cancel a synchronous kernel read. A separate helper process could improve isolation but adds transport/lifecycle cost and does not guarantee termination of an uninterruptible kernel task; no new helper, daemon, dependency or privilege is warranted for this slice.

**Limits and migration:** This bounds application waiting on samples under ordinary scheduling, not OS scheduling, terminal I/O, pathological thread teardown or hard real-time process death. An arbitrary kernel read remains uncancellable; snapshot/doctor remain synchronous with no read deadline. Process restart is required after a shutdown timeout. Snapshot JSON 0.1, source availability reasons, polling flags and pure Core/protocol APIs are unchanged. Fixtures must remain trusted/static. No new unsafe code, dependency, runtime network access or host configuration is introduced.

**Verification:** Deterministic blocked callbacks exercise explicit timeout, repeated shutdown/Drop, permanent admission, late publication suppression, deadline boundary, captured-destructor stalls and panic cleanup. Linux PTY subprocesses exercise q/raw Ctrl-C/SIGINT/SIGTERM and the no-input watchdog at a 60000ms interval, requiring exact termios/cursor/alternate-screen restoration before diagnostics. These callbacks are simulations, not uninterruptible-kernel or performance validation. Actual commands, independent review and native CI belong to [issue #43 evidence](../.AGENTS/worklogs/issue-43.md).

## ADR-024 — typed network inventory contracts and source availability (2026-10-17)

**Status:** proposed for Task AG-02 in `lidb-core`.

**Context:** LiDB requires deep network diagnostics (interfaces, routes, socket tables) without violating its core architectural principles: pure platform-agnostic core contracts, bounded resource use, truthful representation of missing or privileged data, and resistance against terminal injection attacks. This entry is renumbered from its candidate's ADR-022 to avoid colliding with PR #35's existing Core decision; ADR-023 belongs to lifecycle PR #45. These vectors allocate; no zero-allocation implementation is claimed.

**Decision:** Define structured network records (`InterfaceRecord`, `RouteRecord`, `SocketRecord`) and a bounded `NetworkReport` (schema `0.1`) in `lidb-core::network`. Differentiate empty tables from failed source reads using `SourceAvailability` (`Available`, `Unsupported`, `Disabled`, `PermissionDenied`, `TemporarilyUnavailable`, `Error`). Enforce address family consistency (destination vs gateway, local vs remote endpoint), bounded prefix lengths, bounded table sizes (64 interfaces, 1,024 routes, 2,048 sockets), and strip or reject ASCII control characters.

**Alternatives:** Combining network inventories into `Snapshot` as pseudo-metrics would obscure topology and bloat scalar metrics. Fabricating zeroes or empty tables when `/proc/net/*` is unreadable would mislead operators regarding security and visibility. Dynamic unbounded vectors would introduce memory-exhaustion vectors in busy environments.

**Consequences:** Downstream collectors (`lidb-collect`) and terminal renderers (`apps/lidash`) have strongly-typed contracts for network data with clear provenance and drop accounting. Unprivileged environments truthfully report `PermissionDenied` or `Unsupported` rather than producing misleading empty state.

## ADR-025 — route report provenance and lossless conversion (2026-10-23)

**Status:** implemented proposal in issue #49, explicitly stacked on route PR #48 and contract PR #46; integration/phase acceptance pending.

**Context:** `routes --json` serialized only route/status/drop fields, losing live/fixture provenance, source IDs and timing. Text concealed reasons and described failed reads as an empty observation. `populate_into` discarded upstream omissions and relabeled any report context. A new `NetworkReport` also claimed all sources were available before any read.

**Decision:** Route-only JSON declares schema `0.1`, mode, collector-local batch time/duration, clock source and stable family source IDs, retaining its existing fields. Start offset and duration derive from one captured `Instant`, including any scheduling gap before source reading. The CLI renders that report's own mode and each family reason; empty observation is distinguished from failure and omitted records. Uncollected generic tables default to explicit disabled/not-collected states. Keep numeric Snapshot JSON `0.1` unchanged.

`populate_into` returns `Result`, rejects known time/mode/window or asserted-namespace mismatch atomically, and rejects unequal family states because one aggregate state cannot represent them losslessly. It appends retained records and saturating upstream omissions, while destination-capacity omissions remain separately counted in the same total. Matching timestamps cannot establish common clock domains; callers must already know that both reports belong to the same collector. Standalone `collect_routes` has a fresh single-call domain at zero; `LinuxCollector::routes` shares its collector's snapshot clock.

**Alternatives:** Passing only a mode to the renderer leaves JSON ambiguous. Silently choosing one family's success/error or treating a lost prefix as an empty table hides evidence. Adding another transport, listener or generic imported-report deserializer does not solve provenance and is outside this local slice.

**Migration / limits:** These APIs are in unmerged/pre-stable candidates, not a published stable contract. Route JSON gains additive metadata; `populate_into` callers must handle its typed result, match the known context and retain independent family states when conversion is rejected. No new dependency, privilege, unsafe code, source read, listener or host change. Procfs scope is the current process view; namespace identity, route selector/flag semantics, temporary parser retention, cross-domain identity and hard read deadlines remain open. No complete route-policy lookup, connectivity or production overhead is inferred. Actual evidence is in [issue #49](../.AGENTS/worklogs/issue-49.md).
## ADR-026 — IPv6 route selectors, route flags, and bounded parser retention (2026-10-31)

**Status:** implemented proposal in issue #50, explicitly stacked on report PR #51, route PR #48, and contract PR #46; integration/phase acceptance pending.

**Context:** Linux `/proc/net/ipv6_route` parsing in PR #48 extracted destination, gateway, and metric, but ignored source selector columns 2/3 (`src_ip`, `src_prefix`) and route flags column 8 (`flags`). Consequently, two source-address-dependent routing (SADR) entries with identical destinations but distinct source prefixes collapsed into identical `RouteRecord` values, falsely triggering duplicate-route errors and invalidating the entire IPv6 table. Furthermore, routes differing only in flags (such as `RTF_UP` vs `RTF_REJECT`) collided as duplicates. The parsers also lacked upfront size bounds on public entry points, allocated intermediate line vectors, and truncated records post-parse without validating malformed overflow tails.

**Decision:**
1. Extend `RouteRecord` in `lidb-core::network` with `source_prefix: Option<IpAddr>`, `source_prefix_len: Option<u8>`, and `flags: Option<u32>`, deriving `PartialOrd, Ord, Hash`. Address family consistency between destination and source prefix is strictly validated.
2. In `lidb-collect::route`, enforce `MAX_SOURCE_BYTES` (1 MiB) and reject ASCII control characters on public parser entry points.
3. Stream lines lazily in `parse_v4_routes` and `parse_v6_routes`, preserving IPv4 flags (col 3), IPv6 source selectors (cols 2 & 3), and IPv6 flags (col 8).
4. Bound retained records and deduplication lookups using a `BTreeSet<RouteRecord>` capped at `MAX_NETWORK_ROUTES` (1,024).
5. Retain omission counts in `ParsedRoutes.dropped_routes`. Validate syntax and column constraints on all overflow tail lines, ensuring malformed lines fail with `SourceAvailability::Error` rather than being silently discarded.
6. In `apps/lidash`, format source prefix selectors (`from <src>/<len>`) when present, adhering to Linux `ip -6 route` conventions.

**Alternatives:** Treating SADR routes or reject routes as unsupported would losslessly fail valid Linux configurations. Silently dropping excess lines without syntax validation would permit corrupt data sources to pass undetected when tables exceed 1,024 entries.

**Migration / limits:** `RouteRecord` gains additive fields and accessors. Public parser functions `parse_v4_routes` and `parse_v6_routes` return `Result<ParsedRoutes, SourceAvailability>`, where `ParsedRoutes` dereferences to `[RouteRecord]` and implements `IntoIterator`. Actual evidence is recorded in [issue #50](../.AGENTS/worklogs/issue-50.md).

## ADR-027 — read-only network interface metadata and namespace collection (2026-11-06)

**Status:** implemented proposal in issue #53 (Task AG-04), explicitly stacked on PR #52 (`agent/antigravity/issue-50-routes`).

**Context:** Operators need read-only network interface metadata (index, MTU, operational state, MAC address, link speed, decoded flags) and best-effort network namespace context without requiring netlink, root privileges, or external network tools (`ip link`, `ifconfig`). Linux exposes interface attributes in `/sys/class/net/<iface>/` and namespace descriptors in `/proc/self/ns/net`. Collection must remain size-bounded, truthful when devices lack speed or disappear during iteration, and strictly protected against fixture directory traversal and symlink escapes.

**Decision:**
1. Implement `lidb-collect::interface` module collecting interface metadata from `/sys/class/net` and best-effort namespace identity from `/proc/self/ns/net`.
2. Map `operstate` strings to `InterfaceOperState` with standard fallback to `Unknown`. Parse link speed in Mbps from `speed`, treating missing, negative (`-1` on loopback or disconnected ethernet), or unsupported speed as `None` without collection error.
3. Decode standard Linux interface flags from `<linux/if.h>` (`UP`, `BROADCAST`, `LOOPBACK`, `RUNNING`, `MULTICAST`, etc.).
4. Detect namespace identity from `/proc/self/ns/net` via stat inode or `net:[<inode>]` target into `NetworkNamespace`.
5. Enforce `MAX_NETWORK_INTERFACES = 64` capacity limits, tracking excess devices in `dropped_interfaces`. Handle disappearing interfaces during iteration gracefully without aborting the batch.
6. Enforce strict symlink security: live sysfs symlinks are verified to remain within sysfs, and fixture-mode symlinks escaping the fixture root are rejected.
7. Expose `InterfaceReport` (schema `0.1`) with `populate_into(&self, report: &mut NetworkReport) -> Result<(), NetworkError>` matching the route report contract.
8. Add CLI `interfaces` command (aliases: `interface`, `iface`) and `--json` format to `apps/lidash`.

**Alternatives:** Shelling out to `ip link` introduces subprocess execution, shell injection risks, and external dependencies. Loosening fixture symlink checks would allow path traversal vulnerabilities.

**Migration / limits:** Pure additive feature. Non-Linux platforms report `SourceAvailability::Unsupported` cleanly. Actual evidence is in [issue #53](../.AGENTS/worklogs/antigravity-ag-04.md).

## ADR-028 — read-only TCP and UDP socket observations (2026-11-06)

**Status:** implemented proposal in issue #55 (Task AG-05), explicitly stacked on PR #54 (`agent/antigravity/ag-04-interfaces`).

**Context:** Operators need read-only network socket visibility (protocol, local and remote endpoints, connection states, and socket inodes) across IPv4 and IPv6 without requiring netlink, root privileges, or external network tools (`ss`, `netstat`). Linux exposes TCP and UDP sockets in `/proc/net/{tcp,tcp6,udp,udp6}`. Socket collection must remain strictly bounded, truthful when sources fail or are denied, and respectful of operator privacy boundaries (no socket-to-PID mapping or process environment inspection).

**Decision:**
1. Implement `lidb-collect::socket` module parsing `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/net/udp`, and `/proc/net/udp6` into structured `SocketRecord` entries.
2. Parse IPv4 addresses from 8-hex little-endian procfs representations into `IpAddr::V4`.
3. Parse IPv6 addresses from four 32-bit words formatted in host byte order, converting them to canonical network octets via `.to_le_bytes()`.
4. Parse connection states via standard Linux TCP state mappings into `SocketState`.
5. Map unconnected endpoints (`0.0.0.0:0` or `:::0`) to `remote_address: None` and `remote_port: None`.
6. Enforce strict privacy: socket collection reads only metadata from procfs network tables; it never inspects `/proc/<pid>` or attempts to correlate sockets to PIDs.
7. Enforce `MAX_NETWORK_SOCKETS = 2048` capacity bounds, tracking excess records in `dropped_sockets`. Validate malformed overflow records even when capacity is exceeded.
8. Distinguish empty tables (`Available` with 0 records) from missing or permission-denied sources.
9. Expose `SocketReport` (schema `0.1`) with `populate_into(&self, report: &mut NetworkReport) -> Result<(), NetworkError>`.
10. Add CLI `sockets` command (aliases: `socket`, `sock`) and `--json` format to `apps/lidash`.

**Alternatives:** Shelling out to `ss` or `lsof` requires external binaries and privileges, and scanning `/proc/<pid>/fd` violates privacy constraints and risks high overhead.

**Migration / limits:** Pure additive feature. Non-Linux platforms report `SourceAvailability::Unsupported` cleanly. Actual evidence is recorded in [issue #55](../.AGENTS/worklogs/antigravity-ag-05.md).

## ADR-029 — unified network report collection and interactive terminal dashboard (2026-11-06)

**Status:** implemented proposal in issue #57 (Task AG-06), explicitly stacked on socket PR #56, interface PR #54, and route PR #52; integration/phase acceptance pending.

**Context:** Phase 2 introduced distinct network collection modules for routes (`lidb-collect::route`), interface metadata and namespace attribution (`lidb-collect::interface`), and socket endpoints (`lidb-collect::socket`). Operators require a unified collection entry point (`LinuxCollector::network`) that captures full host network diagnostics in a single coherent snapshot with a shared monotonic timestamp domain. Furthermore, terminal operators need interactive visibility into interfaces, routes, sockets, and namespace identity directly in `lidash` without navigating multiple standalone CLI invocations.

**Decision:**
1. Implement `LinuxCollector::network(&self) -> NetworkReport` in `lidb-collect`, populating interfaces, routes, and socket records into a consolidated `NetworkReport` (schema `0.1`).
2. Share a single monotonic timestamp domain (`monotonic_ns`) across all three sub-collections within the unified network sample, measuring overall batch collection duration.
3. Handle route population gracefully: if `populate_into` reports `RouteSourceStatusMismatch` due to unequal IPv4/IPv6 source states, preserve all observed routes and populate the report with the consolidated status rather than discarding routing data.
4. Add the `network` command (alias: `net`) with `--json` format support to `apps/lidash`. Render structured textual summaries in `output::network_text` detailing active network namespace, interfaces, routing table entries, and socket states.
5. In `apps/lidash::tui`, introduce `Tab::Network` (key '3' or Tab/Left/Right cycling). Render dedicated interface, route, and socket tables alongside namespace identity and source status indicators.
6. Gracefully adapt the interactive TUI to narrow and small terminal viewports (`area.height <= 10`), rendering compact summaries without clipping or control character injection.

**Alternatives:** Keeping routes, interfaces, and sockets exclusively as separate sub-commands forces operators to correlate timestamps manually and prevents unified interactive monitoring in the TUI.

**Migration / limits:** Pure additive feature. Non-Linux platforms report `SourceAvailability::Unsupported` cleanly. Actual evidence is recorded in [issue #57](../.AGENTS/worklogs/antigravity-ag-06.md).

## ADR-030 — offline diagnostic evidence export and bounded terminal history (2026-11-06)

**Status:** implemented proposal in issue #59 (Task AG-07), explicitly stacked on PR #58 (`agent/antigravity/ag-06-network-ui`); integration/phase acceptance pending.

**Context:** Operators troubleshooting degraded Linux hosts or capturing support bundles require a consolidated, self-contained evidence export command that packages host metric observations, capability diagnosis (`doctor`), and full network telemetry into a structured JSON or human-readable format. Furthermore, when analyzing transient spikes or regressions in the interactive TUI, operators need time-travel history navigation through recent samples without infinite memory growth or unbounded retention.

**Decision:**
1. Implement the `export` command (alias: `bundle`) in `apps/lidash`, supporting `--output PATH` and `--json`.
2. Package evidence into `EvidenceExport` (schema `0.1`, type `offline_diagnostic_evidence`) combining host snapshot, source doctor capabilities, and unified network report.
3. Explicitly declare strict privacy boundaries in `EvidenceExport::privacy_declaration`: non-root, read-only, metadata-only; zero packet payloads, zero decrypted TLS, zero environment variables, zero process arguments, and zero secrets.
4. If `--output PATH` is provided, stream output into a buffered file writer safely; otherwise write directly to stdout. Return exit code matching source capability usability (0 if usable/degraded, 1 if no metrics available).
5. In `apps/lidash::tui`, implement an in-memory bounded ring buffer capped at `MAX_VIEW_HISTORY = 120` samples (~2 minutes of history at 1s intervals, ~700 KB RAM).
6. Enable time-travel history inspection via `[` / `,` (step backward) and `]` / `.` (step forward), auto-pausing live updates.
7. Display historical offset and sample age in the header bar (`PAUSED [-N/total]`), and snap back to live streaming immediately when `Space` unpauses.

**Alternatives:** Ad-hoc shell scripting or piping multiple commands together introduces timestamp skews and lacks standard privacy declarations. Unbounded in-memory history risks OOM on constrained hosts.

**Migration / limits:** Pure additive feature. Non-Linux platforms report `SourceAvailability::Unsupported` cleanly. Actual evidence is recorded in [issue #59](../.AGENTS/worklogs/antigravity-ag-07.md).

## ADR-031 — read-only eBPF lifecycle instrumentation and unprivileged fallback (2026-11-07)

**Status:** implemented in Task AG-08 (Phase 4).

**Context:** Operators troubleshooting high-frequency connection churn, transient latency spikes, and socket lifecycle transitions (e.g. `SYN_SENT -> ESTABLISHED`, `CLOSE_WAIT`, `FIN_WAIT_1`, `RESET`) require deeper visibility than periodic polling of `/proc/net/tcp`. eBPF enables low-overhead, in-kernel event capture without polling delays. However, eBPF requires kernel support (>= 4.16), BTF (`/sys/kernel/btf/vmlinux`), and specific permissions (`CAP_BPF` or `CAP_SYS_ADMIN`), and must never violate operator privacy or crash on unprivileged hosts or non-Linux platforms.

**Decision:**
1. Define pure platform-agnostic eBPF contracts in `crates/lidb-core/src/ebpf.rs` (`EbpfEventType`, `EbpfLifecycleEvent`, `EbpfReport`, `EbpfError`).
2. Implement safe C CO-RE program `crates/lidb-collect/bpf/tcp_lifecycle.bpf.c` hooking tracepoint `sock:inet_sock_set_state` via a 256KB ring buffer. Capture strictly metadata (family, endpoints, state transition, duration/latency), zero payload, zero headers, zero memory reads.
3. Implement userspace loader, capability probing, and detach in `crates/lidb-collect/src/ebpf.rs` and `LinuxCollector::ebpf`.
4. Enforce strict capability checks: check `/sys/kernel/btf/vmlinux` and BPF permissions. Report typed availability (`Unsupported` when BTF or OS is missing/non-Linux, `PermissionDenied` when unprivileged, `Available` when attached).
5. Enforce bounded retention: ring buffer cap of `MAX_EBPF_EVENTS = 2048` per report, reporting `dropped_events` on overflow.
6. Add CLI command `ebpf` (aliases: `bpf`, `events`) and `--ebpf` flag in `apps/lidash`, with JSON and human-readable text formatting.
7. Support deterministic offline fixture playback for mock testing and verification across non-Linux and CI systems.

**Alternatives:** Kprobes (`tcp_v4_connect`) are unstable across kernel versions; packet capture (libpcap) violates read-only metadata privacy contracts and imposes high CPU overhead. Tracepoints with CO-RE are stable, safe, and kernel-verified.

**Migration / limits:** Pure additive feature. Non-Linux and unprivileged Linux systems degrade cleanly to typed availability without error.

## ADR-032 — standalone installer, packaging distribution, and verified support matrix (2026-11-08)

**Status:** implemented in Task AG-10 (Phase 5).

**Context:** With the core diagnostics, networking telemetry, terminal experience, and optional eBPF instrumentation completed, operators require a secure, reliable, and standardized mechanism to install, verify, upgrade, and cleanly remove `lidash` on production Linux systems without external package manager dependencies or root escalation requirements. Furthermore, open-source operators require full supply-chain transparency, license compliance verification (SBOM), and an explicit kernel compatibility matrix.

**Decision:**
1. Provide an official POSIX-compliant standalone installer and uninstaller script at `scripts/install.sh`. It automatically detects CPU architecture (`x86_64` and `aarch64`), verifies SHA-256 cryptographic checksums before file placement, installs to `/usr/local/bin` (root) or `~/.local/bin` (unprivileged), and supports `--uninstall` and `--dry-run`.
2. Document end-to-end binary distribution, manual checksum verification, system requirements, and clean uninstallation in `docs/PACKAGING.md`.
3. Provide a complete Software Bill of Materials (SBOM) and third-party license audit in `docs/THIRD_PARTY_LICENSES.md`, confirming that all statically linked libraries use permissive open-source licenses (MIT, Apache-2.0) with zero copyleft or restrictive licenses.
4. Define hardware tiers, Linux kernel version compatibility (from Linux 2.6+ baseline through Linux 4.16+ eBPF), and container runtime environments (Docker, Podman, Kubernetes, WSL2) in `docs/SUPPORT_MATRIX.md`.
5. Maintain zero system modifications: `lidash` remains a single self-contained executable creating zero daemons, services, or config databases.

**Alternatives:** Distributing solely via package managers (.deb/.rpm) introduces maintenance overhead across distinct distributions and delays security patches. Distributing unverified raw binaries without checksum manifests leaves operators vulnerable to incomplete downloads.

**Migration / limits:** Completely backward compatible. No breaking changes to existing CLI flags or schema contracts.

## ADR-033 — interactive eBPF socket lifecycle dashboard tab in TUI (2026-11-09)

**Status:** implemented in Task AG-14 (Phase 5).

**Context:** While ADR-031 introduced offline and CLI-level eBPF socket lifecycle collection via `cargo run -p lidash -- ebpf --json`, operators using the interactive TUI (`lidash tui`) lacked a live, real-time dashboard view for observing in-kernel TCP state transitions (`sock:inet_sock_set_state`). Operators diagnosing connection storms, transient connection resets, or TCP handshake stalls need to inspect active state transitions, process contexts, socket endpoints, and RTTs concurrently with host metrics and network topology.

**Decision:**
1. Extend the TUI view model with Tab `4: eBPF` (`Tab::Ebpf`), expanding the tab bar from 3 to 4 tabs (`1: Metrics`, `2: CPU/Mem`, `3: Network`, `4: eBPF`).
2. Add direct keybinding `'4'` alongside `Tab` and `Shift+Tab` / arrow navigation.
3. Thread eBPF sampling into the background worker and update loop when `--ebpf` is enabled, capturing `collector.ebpf(true)` concurrently with metric snapshots and network reports.
4. Implement dedicated `draw_ebpf` UI view:
   - Header summary banner showing tracepoint name (`sock:inet_sock_set_state`), source availability, event counts, dropped event count, and ring buffer capacity (256KB).
   - Graceful fallback cards displaying typed reasons when disabled (with hint to run with `--ebpf`), permission denied (`CAP_BPF` or `CAP_SYS_ADMIN`), or unsupported platform (missing BTF / non-Linux).
   - Structured tabular view of recent socket lifecycle events displaying Event type, Process comm & PID, Address Family, Source endpoint, Destination endpoint, TCP State Transition (`old -> new`), and Round-Trip Time (`RTT`).
   - Responsive layout adapting to small terminals, compact heights (<= 10 rows), and wide displays.
5. Guarantee `#![forbid(unsafe_code)]` compliance, zero heap allocations on rendering hot paths, and graceful degraded states on unprivileged systems.

**Alternatives:** Embedding eBPF events inside the Network tab would overcrowd the interface and degrade socket table readability. A separate standalone binary would fragment the operator UX.

**Migration / limits:** Completely backward compatible. Purely additive to TUI navigation. Defaults to disabled unless `--ebpf` flag is supplied.

## ADR-034 — live interface bandwidth rates and network health in dashboard tab (2026-11-10)

**Status:** implemented in Task AG-18.

**Context:** Operators using `lidash tui` to troubleshoot network saturation, packet loss, or abnormal traffic spikes require immediate visibility into per-interface transfer rates (`RX Rate` and `TX Rate` in B/s, KB/s, MB/s, or GB/s) and transmission error/drop counts directly on the `3: Network` dashboard tab, rather than having to hunt through the raw unformatted metric stream on Tab 1. Additionally, on quiet, containerized, or unprivileged nodes where no sockets are active, pressing `Enter` previously displayed a minimal "No sockets collected" placeholder instead of providing diagnostic interface metadata.

**Decision:**
1. Thread `Snapshot` into `draw_network` and implement `format_rate_value` and `format_metric_rate` for human-readable bandwidth rates (`B/s`, `KB/s`, `MB/s`, `GB/s`).
2. Dynamically surface live `RX Rate` and `TX Rate` in the `Interfaces` table on Tab 3 (`3: Network`), adjusting layout based on available width:
   - On standard/wide views (width >= 60 chars for the interface widget): `["Name", "State", "MTU", "RX Rate", "TX Rate"]`.
   - On compact views (width < 60 chars): `["Name", "State", "RX Rate", "TX Rate"]`.
3. Expand the `Enter` detail modal on Tab 3:
   - When sockets are present, show selected socket details with an appended network interfaces throughput & error breakdown (`state`, `RX Rate`, `TX Rate`, `errors`, `drops`).
   - When sockets are absent, render the full interface record (state, MTU, MAC, speed, flags, cumulative transfer volume, and error/drop counters).
4. Ensure `#![forbid(unsafe_code)]` compliance, zero heap allocation bottlenecks on the render loop, and graceful handling of missing or unprobed rates.

**Alternatives:** Adding a separate interface-only tab would fragment the network overview. Unformatted raw byte counters require mental arithmetic during high-pressure incident response.

**Migration / limits:** Pure additive UX improvement. Completely backward-compatible.

## ADR-035 — CPU and memory subsystem deep-dive inspector modal and uptime formatting (2026-11-10)

**Status:** implemented in Task AG-19.

**Context:** On Tab 2 (`2: CPU/Mem`), operators previously received a generic placeholder message when pressing `Enter` ("CPU and Memory overview tabs summarize system metrics. Press Tab to switch..."), leaving Tab 2 as the only view without a functional detail inspector modal. Operators diagnosing compute saturation, memory leaks, high swap paging, or CPU steal events need an itemized breakdown of kernel tick states (`user`, `system`, `idle`, `iowait`, `steal`, `nice`, `irq`, `softirq`), physical memory vs. swap consumption, PSI stall percentages, system load averages, and hardware device counts. In addition, raw uptime in seconds lacks immediate readability for multi-day incident analysis.

**Decision:**
1. Implement `format_uptime_duration` converting raw floating-point seconds into human-readable duration strings (e.g. `2d 4h 12m 30s (187950s)`). Use it across both Tab 2 overview and detail inspectors.
2. Replace the static Tab 2 modal with `format_cpu_memory_detail`, presenting a structured four-section deep-dive:
   - **CPU Subsystem**: CPU Busy %, tick counters (user, sys, idle, iowait, steal, nice, irq, softirq), and PSI CPU stall avg10.
   - **Memory Subsystem**: RAM Total, Used, Available, utilization %, and PSI Memory stall avg10.
   - **Swap Space**: Swap Total, Used, Free, utilization %, or explicit indicator when unconfigured.
   - **System Activity & Pressure**: 1m/5m/15m load averages, human-readable uptime, PSI I/O stall avg10, active network and disk device counts, and collector monotonic timestamp.
3. Update keybinding help overlay and documentation to reflect full modal inspector coverage across all four dashboard tabs (`1: Metrics`, `2: CPU/Mem`, `3: Network`, `4: eBPF`).

**Alternatives:** Requiring operators to switch to Tab 1 to inspect ticks or swap paging fragments context during performance triage.

**Migration / limits:** Completely backward-compatible. No breaking API or schema changes.

## ADR-036 — Tab-aware navigation, complete network subsystem inspection, and modal text scrolling (2026-11-10)

**Status:** implemented in Task AG-20.

**Context:** Several usability limitations existed across dashboard navigation and Tab 3 (`3: Network`):
1. `scroll_by` bounded table scroll indices strictly against `snapshot.metrics().len()`, preventing operators from scrolling past metric list bounds when viewing large socket tables or eBPF event rings.
2. In modal views (`view.detail`), pressing `Down`, `Up`, `j`, or `k` inadvertently altered underlying table item selection and reset text scroll, rather than scrolling the open modal text line-by-line as documented.
3. On Tab 3, routing tables were omitted from the modal view entirely, and truncated when fitting into the main view without indicating that additional routes existed.

**Decision:**
1. Make `scroll_by` tab-aware, clamping scroll offsets to `metrics.len()` on Tab 1/2, `sockets.len()` on Tab 3, and `events.len()` on Tab 4.
2. Fix modal navigation so `Down`, `Up`, `j`, and `k` scroll wrapped text line-by-line when `view.help` or `view.detail` is active. Provide `Home` and `End` text jump support (`text_scroll = 0` / `u16::MAX`).
3. Add dedicated `n` (next) and `p` (previous) keys allowing operators to step through items seamlessly both in normal table views and inside active detail modals.
4. Enhance Tab 3 detail modal with `format_network_detail`, structured into four rich sections: Selected Socket, Network Interfaces Throughput & Errors, Active Routing Table (with destination, gateway/on-link, interface, metric, and family), and Diagnostics Status & Namespace Attribution.
5. Update table headers on Tab 3 to indicate when items are clipped (e.g. `Routes (showing 4 of 12)`).

**Alternatives:** Adding separate sub-tabs or complex modal focus trees would increase visual noise and cognitive load during triage.

**Migration / limits:** Completely backward-compatible additive enhancements. `#![forbid(unsafe_code)]` preserved across all crates.

## ADR-037 — Interactive real-time search and substring filtering in terminal dashboard (2026-11-11)

**Status:** implemented in Task AG-21.

**Context:** On hosts with dozens to hundreds of active metrics (Tab 1), sockets (Tab 3), or eBPF lifecycle events (Tab 4), operators troubleshooting active incidents must rapidly locate specific targets (e.g. `eth0`, `cpu`, `swap`, `80`, `listen`, `5432`, `nginx`, `close`) without having to manually scroll through long unorganized tables. Previously, no search or filtering facility existed in `lidash tui`.

**Decision:**
1. Introduce real-time substring filtering in `apps/lidash/src/tui.rs` managed by `view.filter: String` and `view.filtering: bool` (with `View::handle_key`).
2. Bind `/` to activate interactive search mode on filterable tabs (`Metrics`, `Network`, `eBPF`):
   - While `view.filtering`: printable non-control keystrokes (without `Ctrl`/`Alt` modifiers, bounded to `MAX_FILTER_LEN = 128` characters) append to `view.filter`, `Backspace` deletes characters, `Enter` trims/normalizes whitespace-only queries and confirms table navigation, and `Esc` cancels search input and clears the query. Table results update incrementally in real time on every character typed.
   - When not in input mode, `c` clears the active filter (including inside detail/help modals), and `Esc` clears any active filter before quitting.
3. Apply case-insensitive substring matching across:
   - **Tab 1 (`1: Metrics`)**: matches metric name, source, unit, and rendered state/value.
   - **Tab 3 (`3: Network`)**: matches socket protocol, address family (`ipv4`/`ipv6`), rendered local/remote endpoints (`ip:port` and bracketed IPv6 `[ip]:port`), state, and inode.
   - **Tab 4 (`4: eBPF`)**: matches process command, PID, event type, address family (`ipv4`/`ipv6`), rendered local/remote endpoints (`ip:port` and bracketed IPv6 `[ip]:port`), and old/new state transitions.
4. Dynamically bound `view.scroll_by` against the filtered item counts (`view.filtered_metrics`, `view.filtered_sockets`, `view.filtered_ebpf_events`), clamping stale scroll offsets before stepping so navigation does not stick after list shrinking.
5. Display active filter status (preserving original trimmed casing in `filter_display()`) and match ratios across widget titles (e.g. `Metrics 1..10 of 12 [Filter: "cpu" (12/85 matched)]` and `Sockets (0 of 25) [Filter: "5432"]`), the top header block, and bottom shortcuts bar.
6. Support filter-aware deep-dive detail modals on Tab 1, Tab 3, and Tab 4, inspecting the currently selected filtered item or indicating when zero items match.

**Alternatives:** Regex-based filtering adds complex dependencies and error states. Incremental substring search is low-overhead in-memory, intuitive, and matches standard terminal tools (`less`, `htop`, `lazygit`).

**Migration / limits:** Completely backward-compatible additive feature. `#![forbid(unsafe_code)]` preserved across all crates.

## ADR-038 — Block-device Disk I/O panel and detail inspector on CPU/Memory tab (2026-11-11)

**Status:** implemented in Task AG-22.

**Context:** `LinuxCollector` already collects per-device `/proc/diskstats` counters and derived read/write rates (`disk.state`, `disk.<dev>.{read,write}.{bytes,bytes_per_second}`), and `Tab 2` (`2: CPU/Mem`) exposes CPU I/O wait ticks and PSI I/O stall percentages (`pressure.io.some.avg10.percent`). However, `Tab 2` previously omitted block-device throughput tables, and its `Enter` detail modal showed only `Active Disk Devices: {disk.state}`, requiring operators investigating I/O contention to switch to `Tab 1` and search raw dotted metric names. Additionally, `View::filtered_item_count` for `Tab::CpuMemory` previously counted raw snapshot metrics rather than displayed items.

**Decision:**
1. Extract [`collect_disk_io_rows`](../apps/lidash/src/tui.rs) in `apps/lidash/src/tui.rs` to group `disk.<dev>.{read,write}.{bytes,bytes_per_second}` observations deterministically in `BTreeMap` device order using prefix/suffix stripping (`strip_prefix("disk.")` + exact `.read.bytes` / `.write.bytes` / `.bytes_per_second` suffixes), supporting device names containing dots (e.g. `loop.0`, `nvme0n1p1`) while excluding `disk.state`.
2. Add shared binary unit formatters (`format_binary_scaled`, `format_bytes_value`, `metric_as_f64`, `format_metric_bytes`) so Disk I/O throughput (`B/s`–`TB/s`) and cumulative byte totals (`B`–`TiB`) render consistently across wide and narrow terminals without inventing zeros for unavailable metrics.
3. Upgrade `draw_cpu_mem`:
   - On standard/tall terminals (`area.height >= 15 + psi_height` in body, i.e., `>= 19` when unwrapped 2-line `PSI & Load` on `width >= 48` and `>= 20+` on narrow or wrapped layouts), render a dedicated scrollable `Disk I/O (/proc/diskstats)` table below `PSI & Load` (`Device`, `Read Rate`, `Write Rate`, `Total Read`, `Total Write` on `width >= 70`; `Device`/`Read/s`/`Write/s` on `48 <= width < 70`; `Dev`/`R/s`/`W/s` on `width < 48`).
   - Classify rate status via `classify_disk_rate_status` and surface `[awaiting rate baseline]` (`[baseline]` when the full title exceeds panel width) for initial samples, `[rate error]` / `[rate denied]` / `[rate unavailable]` when rate computation fails, and explicit typed `disk.state` failure messages when `/proc/diskstats` is unsupported, denied, or empty.
   - On shorter medium terminals (`psi_base_lines + compact_lines <= area.height - 12`, i.e., `15 <= area.height < 19` on `width >= 48` when the summary fits cleanly on one line), append a concise `Disk I/O` summary inside `PSI & Load`, suppressing it when wrapping would clip metrics.
4. Extend `format_cpu_memory_detail` with a fifth section (`--- Block Devices / Disk I/O (/proc/diskstats) ---`) reporting `Source Status: available (<n> device|devices)` (or the typed `disk.state` unavailable explanation without duplication) and per-device read/write rates, cumulative human/raw byte totals, and typed unavailability reasons.
5. Align `View::filtered_item_count` on `Tab::CpuMemory` with `collect_disk_io_rows(&update.snapshot).len()` so keyboard scrolling bounds cleanly against displayed block devices, while ignoring `n`/`p` inside Tab 2's host-wide detail modal and Help view so text scroll is preserved.

**Alternatives:** Adding a fifth top-level tab solely for block devices would fragment CPU I/O-wait and PSI I/O stall correlation. Surfacing `/proc/diskstats` directly alongside CPU ticks and PSI I/O pressure keeps symptom correlation in one view with zero schema or collector overhead.

**Migration / limits:** Purely additive UI/presentation slice over existing `/proc/diskstats` snapshot metrics. `#![forbid(unsafe_code)]` and read-only guarantees remain unchanged.

## ADR-039 — Universal substring search and filtering on Tab 2 Disk I/O view (2026-11-17)

**Status:** implemented in Task AG-23.

**Context:** Task AG-22 surfaced per-device `/proc/diskstats` tables, compact summaries, and Section 5 detail inspection on `Tab 2` (`2: CPU/Mem`). However, `/` search activation remained gated off on `Tab::CpuMemory`, its footer omitted `/ search`, and active search queries carried over from Tabs 1, 3, or 4 were ignored by Tab 2's Disk I/O views despite appearing in the header/footer filter badge.

**Decision:**
1. Enable `/` interactive substring search across all four top-level tabs (`Tab::Metrics`, `Tab::CpuMemory`, `Tab::Network`, `Tab::Ebpf`), unify the header filter badge and footer `/ search` hint, and update `HELP_TEXT` and [lidash README](../apps/lidash/README.md) accordingly.
2. Derive `Clone, Copy` on `DiskIoRow` and add [`filter_matches_disk`](../apps/lidash/src/tui.rs) plus shared helper `filter_disk_io_rows` matching device names, formatted rates/byte totals, raw byte counters, and typed unavailability reasons case-insensitively without regex dependencies (`contains_case_insensitive`).
3. Bind `View::filtered_item_count` on `Tab::CpuMemory` directly over `collect_disk_io_rows` without extra filtered-vector allocations so `Up`/`Down`/`PageUp`/`PageDown` navigation clamps against active filter results.
4. Thread `filter_query` into `draw_cpu_mem`, `draw_disk_io_panel` (with border-aware `area.width - 2` title fallbacks using `.chars().count()` and explicit zero-match diagnostics), `format_disk_io_compact_line`, and `format_cpu_memory_detail` (title badge, filtered Section 5 `[matched/total matching "<q>"]` header, and filtered device list).

**Alternatives:** Keeping `/` disabled on `Tab 2` leaves an inconsistent UX whenever operators switch tabs with an active filter or filter block devices by controller/prefix (`nvme`, `loop.`, `dm-`) on hosts with up to 64 devices.

**Migration / limits:** Additive in-memory UI filtering over existing bounded block-device rows (`MAX_DEVICES = 64`). `#![forbid(unsafe_code)]` and read-only guarantees remain unchanged.

## ADR-040 — End-to-end Network tab filtering, border-safe panel titles, and truthful Table row ranges (2026-12-01)

**Status:** implemented in Task AG-24.

**Context:** Prior filtering on `Tab 3` (`3: Network`) filtered only the `Sockets` subpanel and selected socket inspector while leaving `Interfaces`, `Routes`, the compact `Network Overview`, and Sections 2–3 of `format_network_detail` unfiltered. In addition, Table panels across `Tab 3` (`Interfaces`, `Routes`, `Sockets`) and `Tab 4` (`Events`) computed visible data capacity with `height.saturating_sub(2)` rather than `height.saturating_sub(3)` (omitting the header row; and `rows[1].height` rather than the `< 80`-width stacked subpanel height), causing range indicators like `Sockets 1..N of M` to overstate visible rows by 1, while long filter queries on Tabs 1, 3, and 4 could clip panel titles without border-width fallbacks.

**Decision:**
1. Add [`filter_matches_interface`](../apps/lidash/src/tui.rs) (matching name, operational state, MAC address, MTU, link speed, flags, and optional RX/TX throughput strings) and [`filter_matches_route`](../apps/lidash/src/tui.rs) (matching destination CIDR, gateway or `direct / on-link`, interface, address family, metric, and optional source prefix) reusing `contains_case_insensitive` and shared helper `interface_rates`.
2. Filter `Interfaces` and `Routes` alongside `Sockets` across `draw_network` (both split tables and `<= 10` compact overview) and `format_network_detail` Sections 2–3 (`[matched/total matching "<q>"]` headers and explicit zero-match diagnostics when non-empty collections match nothing).
3. Extract lazy border-aware [`pick_fitting_title`](../apps/lidash/src/tui.rs) (`area_width.saturating_sub(2)`) and [`collection_panel_title`](../apps/lidash/src/tui.rs), unifying title truncation fallbacks across `Metrics`, `Disk I/O`, `Interfaces`, `Routes`, `Sockets`, and `eBPF Events`, and wrap narrow empty-filter paragraphs consistently.
4. Standardize visible Table data-row capacity on `panel_area.height.saturating_sub(3).max(1)` across `Interfaces`, `Routes`, `Sockets`, `Events`, and `Metrics` after computing each subpanel's actual `Rect` (`iface_area` / `route_area`).

**Alternatives:** Filtering only `Sockets` on `Tab 3` forces operators investigating a specific NIC, VPN tunnel, or subnet (e.g., `wg0` or `10.0.0.`) to scan unfiltered interface and route tables alongside filtered sockets.

**Migration / limits:** Additive in-memory UI filtering over already-bounded collections (`MAX_NETWORK_INTERFACES`, `MAX_NETWORK_ROUTES`, `MAX_NETWORK_SOCKETS`, `MAX_EBPF_EVENTS = 2048`). `#![forbid(unsafe_code)]` and read-only guarantees remain unchanged.

## ADR-041 — Live Network interface Speed and Error/Drop health columns on Tab 3 (2026-12-04)

**Status:** implemented in Task AG-25.

**Context:** [`LinuxCollector::transfers`](../crates/lidb-collect/src/lib.rs) already emits `network.<name>.{rx,tx}.{errors,drops}` into each [`Snapshot`](../crates/lidb-core/src/snapshot.rs), and [`InterfaceRecord::speed_mbps`](../crates/lidb-core/src/network.rs) captures sysfs link speed when readable, yet the live `Interfaces` table on `Tab 3` (`3: Network`) previously surfaced only `Name`, `State`, `MTU`, `RX Rate`, and `TX Rate`. Operators had to pause or open the `Enter` detail modal to detect non-zero interface errors/drops or inspect link speed.

**Decision:**
1. Add [`format_interface_speed`](../apps/lidash/src/tui.rs) (`10000` -> `10G`, `2500` -> `2.5G`, `100` -> `100M`, unavailable `None` -> `"-"`) and extend [`filter_matches_interface`](../apps/lidash/src/tui.rs) so `/` filtering matches compact speed labels alongside `{speed} Mbps` and non-empty `Err/Drop` summaries.
2. Add [`summarize_interface_counter_pair`](../apps/lidash/src/tui.rs) and [`interface_error_drop_summary`](../apps/lidash/src/tui.rs) to combine `network.<name>.{rx,tx}.errors` and `network.<name>.{rx,tx}.drops` strictly from available integer observations (`Rule R04`: missing or non-available counters render `"-"` or `"{v}+"` rather than fabricating zero).
3. Unify `Interfaces` table row construction in [`draw_network`](../apps/lidash/src/tui.rs) across three responsive width tiers (`< 60`: `Name/State/RX Rate/TX Rate`; `>= 60`: adds `MTU` and `Err/Drop` while preserving readable rates at 120-column split width; `>= 76`: adds `Speed`) and bold (`Modifier::BOLD`) any interface row with non-zero errors or drops across all widths, preserving monochrome `--no-color` compatibility.

**Alternatives:** Showing `Err/Drop` inside `Network Diagnostics Status` only would conflate collector buffer drops (`dropped: N`) with per-interface kernel packet errors/drops and hide which interface is affected. Adding all 7 columns unconditionally at narrow widths (`< 60`) would truncate `RX Rate` and `TX Rate`.

**Migration / limits:** Pure presentation-layer enhancement over existing snapshot counters and `InterfaceRecord` metadata. `#![forbid(unsafe_code)]`, unprivileged read-only behavior, and bounded collection contracts remain unchanged.

## ADR-042 — Interactive Network section focus (`s`/`S`) and independent Interfaces/Routes/Sockets scrolling on Tab 3 (2026-12-05)

**Status:** implemented in Task AG-26.

**Context:** Prior to this change, `Tab 3` (`3: Network`) scrolled only the `Sockets` table via `View::scroll` while `Interfaces` and `Routes` truncated entries beyond `panel_area.height.saturating_sub(3).max(1)`. On narrow/stacked `< 80`-column SSH terminals (where `iface_area` and `route_area` drop to 1–2 visible data rows) or hosts with many interfaces/routes, later entries could not be scrolled directly in the live dashboard.

**Decision:**
1. Add [`NetworkPanel`](../apps/lidash/src/tui.rs) (`Interfaces`, `Routes`, `Sockets`, defaulting to `Sockets` to preserve existing Tab 3 scroll behavior) alongside per-panel scroll offsets (`iface_scroll`, `route_scroll`, and `scroll`) on [`View`](../apps/lidash/src/tui.rs).
2. Wire `s`/`S` in `View::handle_key` (outside help, detail modal, and filter input mode on `Tab::Network`) to cycle active panel focus, route `Up/Down`/`j/k`/`n/p`/`PageUp/PageDown`/`Home/End` and `filtered_item_count` through the active panel's filtered slice, and share `reset_scrolls` / `active_scroll_mut` helpers cleanly across tab switches and filter updates.
3. Unify `Interfaces`, `Routes`, and `Sockets` title/border rendering via [`network_panel_title`](../apps/lidash/src/tui.rs) and [`network_panel_block`](../apps/lidash/src/tui.rs), surfacing `Focus[s]: <panel>` in `Network Diagnostics Status`, monochrome `Modifier::BOLD` borders/titles plus `" *"` focus markers, and `.skip(start).take(data_cap)` paging across all three panels while preserving existing un-scrolled & filtered title contracts.

**Alternatives:** Scrolling all three Network panels from a single offset or keeping `Interfaces`/`Routes` static forces operators with >2 NICs/routes on small terminals to pause and inspect the full-screen modal. Assigning `s` / `S` avoids conflicting with existing global bindings (`Tab`, `Left/Right`, `1..4`, `/`, `c`, `[`/`]`, `n`/`p`).

**Migration / limits:** Presentation-layer navigation over existing bounded collections (`MAX_NETWORK_INTERFACES`, `MAX_NETWORK_ROUTES`, `MAX_NETWORK_SOCKETS`). `#![forbid(unsafe_code)]` and read-only guarantees remain unchanged.

## ADR-043 — Section-aware Network detail modal (`Interface` / `Route` / `Socket`) and active-panel `n`/`p` stepping on Tab 3 (2026-12-15)

**Status:** implemented in Task AG-27.

**Context:** Task AG-26 introduced `s`/`S` section focus switching and independent scrolling (`iface_scroll`, `route_scroll`, `scroll`) across `Interfaces`, `Routes`, and `Sockets` on `Tab 3` (`3: Network`), but pressing `Enter` still opened a hardcoded `Socket detail` modal keyed exclusively to `view.scroll`, and pressing `n`/`p` in detail mode still stepped only `NetworkPanel::Sockets`.

**Decision:**
1. Add [`NetworkPanel::detail_heading`](../apps/lidash/src/tui.rs) (`Interface detail`, `Route detail`, `Socket detail`) and `View::active_scroll` so `Tab::Network` `Enter` modals reflect the focused section and active scroll offset.
2. Extend [`format_network_detail`](../apps/lidash/src/tui.rs) with section-aware `network_panel` selection: Section 1 surfaces the focused `Selected Interface [k/N]`, `Selected Route [k/N]` (including `source_prefix` when present, `direct / on-link` gateways, metric, and address family), or `Selected Socket [k/N]`, while reusing `filtered_ifaces`, `filtered_routes`, `filtered_sockets`, and shared helper [`write_interface_summary`](../apps/lidash/src/tui.rs) across Sections 1–3.
3. Route `n`/`p` in detail mode directly through `View::scroll_by`, stepping `iface_scroll`, `route_scroll`, or `scroll` in sync with the displayed modal section.

**Alternatives:** Keeping `Enter` tied solely to `Sockets` leaves scrolled `Interfaces` and `Routes` entries detached from detail inspection. Splitting `Interfaces` and `Routes` into separate modals that drop subsystem context would remove the unified full-report view operators rely on when scrolling wrapped detail text.

**Migration / limits:** Presentation-layer modal refinement preserving existing default `Socket detail` layout when `NetworkPanel::Sockets` is active. `#![forbid(unsafe_code)]` and read-only guarantees remain unchanged.

## ADR-044 — Publish verified `0.x.y` releases as standard `Latest` GitHub Releases (2026-12-15)

**Status:** implemented in Task AG-28 (maintainer-approved).

**Context:** Prior releases `v0.0.1` through `v0.0.28` shipped verified `x86_64`/`aarch64` binaries, SHA-256 checksums, and build provenance attestations, yet [release.yml](../.github/workflows/release.yml) automatically passed `--prerelease` whenever `LIDB_VERSION` started with `0.`, leaving GitHub's `latestRelease` null and hiding published releases from standard `/releases/latest` links. The maintainer approved promoting existing releases (`v0.0.1`..`v0.0.28`) to full GitHub Releases (`v0.0.28` as `Latest`) and publishing future validated `0.x.y` releases as standard `Latest` releases.

**Decision:**
1. Promote existing GitHub Releases `v0.0.1` through `v0.0.28` (`--prerelease=false`, with `v0.0.28` flagged `--latest`) without modifying any published Git tag SHA or binary artifact.
2. Update [release.yml](../.github/workflows/release.yml) to pass `--latest` instead of `--prerelease` for `0.x.y` releases and drop the now-unused `LIDB_VERSION` environment variable in the publish step.
3. Update [CI_CD.md](CI_CD.md) Guardrail 5 and add a regression check in `tests/ci/test_version.py`.

**Alternatives:** Keeping `--prerelease` on `0.0.x` until `v1.0.0` leaves `latestRelease` unset for users visiting the repository, while jumping immediately to `v1.0.0` would bypass remaining pre-1.0 hardening milestones.

**Migration / limits:** Existing tag immutability, CI gate, cross-architecture binary builds, SHA-256 checks, and attestation gates remain unchanged; `0.0.x` continues to advance in the patch lane.

## ADR-045 — History replay quick-jump (`{`/`}`), cursor-pinning, and collector-monotonic time delta (`dt`) (2026-12-16)

**Status:** implemented in Task AG-29.

**Context:** Prior TUI history replay retained up to `MAX_VIEW_HISTORY = 120` snapshots and allowed stepping one sample at a time via `[` / `]`, but offered no single-key jump to the oldest or newest retained sample, risked `history_cursor` drift if `View::push_update` ran while paused, duplicated freshness formatting in `draw()`, and displayed only wall-clock `age` rather than how far before the latest retained sample a replayed snapshot was captured.

**Decision:**
1. Factor `select_history_offset` on [`View`](../apps/lidash/src/tui.rs), add `jump_history_oldest` (`{`) and `jump_history_newest` (`}`), and advance/clamp `history_cursor` in `View::push_update` when paused so the pinned frame stays accurate across updates.
2. Add [`history_replay_delta`](../apps/lidash/src/tui.rs) using checked monotonic subtraction (`latest.monotonic_ns().checked_sub(current.monotonic_ns())`) to render `dt -X.Xs` only when inspecting an earlier historical sample (`offset > 0` without clock regression), alongside shared helper [`format_update_freshness`](../apps/lidash/src/tui.rs).
3. Document `{` / `}` in `HELP_TEXT` and `apps/lidash/README.md`, and add unit tests covering empty history, jump oldest/newest, paused cursor pinning, `Space` resume, and non-monotonic regression safety.

**Alternatives:** Replacing `age` with `dt` would hide wall-clock staleness when sampling stalls; computing `dt` with `saturating_sub` would mask clock regressions as `-0.0s`.

**Migration / limits:** Bounded in-memory ring remains `MAX_VIEW_HISTORY = 120`. `#![forbid(unsafe_code)]`, read-only operation, and existing `PAUSED [-offset/total]` indicators remain unchanged.

## ADR-046 — Responsive Tab 4 (`eBPF`) columns, RFC-bracketed IPv6 endpoints, and border-safe panel titles (2026-12-16)

**Status:** implemented in Task AG-30.

**Context:** Prior `ebpf_text`, Tab `4: eBPF` (`draw_ebpf`), and the `Tab::Ebpf` `Enter` detail modal formatted eBPF endpoints as unbracketed `{ip}:{port}`, dropped endpoints below width `120` or state transitions below width `85` across nested render loops, and wrote fixed unfiltered `Events` panel titles without narrow-width fallbacks—even though [`format_socket_endpoint`](../apps/lidash/src/output.rs) and `pick_fitting_title` already handled both consistently for Network diagnostics.

**Decision:**
1. Reuse [`format_socket_endpoint`](../apps/lidash/src/output.rs) across [`ebpf_text`](../apps/lidash/src/output.rs), [`draw_ebpf`](../apps/lidash/src/tui.rs), and the `Tab::Ebpf` detail modal so IPv6 addresses always render RFC-bracketed (`[::1]:51234`), and factor shared [`format_ebpf_transition`](../apps/lidash/src/tui.rs).
2. Unify `draw_ebpf` into a single-pass responsive 3-tier `Table` layout (`>= 110` cols: 7 columns with `Family`; `78..110` cols: 6 columns dropping `Family` with fixed/weighted widths preserving transitions and `RTT`; `< 78` cols: 4 columns merging `Source -> Destination` into `Endpoints`).
3. Wrap unfiltered `Events` titles in `pick_fitting_title` (`" Events (shown/total) "` tight fallback) and add unit tests [`ebpf_text_brackets_ipv6_endpoints_cleanly`](../apps/lidash/src/output.rs) and [`ebpf_tab_renders_ipv6_endpoints_and_responsive_layouts`](../apps/lidash/src/tui.rs).

**Alternatives:** Truncating endpoints or hiding columns below `120` columns leaves operators blind on standard `80`-to-`100`-column SSH terminals; keeping duplicate `Row` branches risks wide/narrow formatting drift.

**Migration / limits:** Bounded in-memory event queue remains `1,024` entries (`MAX_EBPF_EVENTS`); `#![forbid(unsafe_code)]`, read-only collection, and schema `0.1` serialization contracts remain unchanged.

## ADR-047 — Responsive narrow-header tab badges and border-safe `LiDB` / `Metrics` panel titles (2026-12-16)

**Status:** implemented in Task AG-31.

**Context:** On terminals narrower than `78` inner header columns, [`draw`](../apps/lidash/src/tui.rs) dropped the `Tabs` bar completely without showing which tab was active, omitted `{ / }` from the footer shortcut hint, and formatted unfiltered top header (`LiDB <mode> | read-only host metrics`) and `Tab 1` (`Metrics`) block titles with raw strings that clipped right borders when filters or long monotonic timestamps appeared on compact panes.

**Decision:**
1. Add [`Tab::label`](../apps/lidash/src/tui.rs) and [`Tab::compact_badge`](../apps/lidash/src/tui.rs) (`[1/4 Metrics]` through `[4/4 eBPF]`) so narrow headers (`inner_header.width < 78`) retain active-tab visibility via a right-aligned bold reversed badge (`>= 52` cols) or inline prefix (`< 52` cols).
2. Wrap the top header title and both unfiltered `Tab::Metrics` table and stacked titles in [`pick_fitting_title`](../apps/lidash/src/tui.rs) with progressively shorter fallbacks, and update the footer history hint to `[ ] { } history`.
3. Add [`header_tabs_and_metrics_titles_adapt_to_narrow_widths`](../apps/lidash/src/tui.rs) covering `80`-col, `79`-col, `54`/`53`-col boundary, `42`-col, filtered `36`-col, and unfiltered long-timestamp `35`-col rendering.

**Alternatives:** Hiding tab state entirely below `80` columns forces blind tab-cycling on compact SSH/tmux panes; wrapping block titles via CSS/layout isn't native to bordered Ratatui `Block` headers.

**Migration / limits:** Minimum supported TUI dimensions remain `35x10`; `#![forbid(unsafe_code)]`, read-only operation, and existing `pick_fitting_title` rules remain unchanged.

## ADR-048 — Adaptive `Tab 2` (`CPU/Mem`) gauges/titles and `Tab 3` (`Network`) compact summary bar (2026-12-17)

**Status:** implemented in Task AG-32.

**Context:** On narrow (`35..79` col) and standard `80..120` col terminals, [`draw_cpu_mem`](../apps/lidash/src/tui.rs) used unguarded 38- and 45-character titles (`" Overall CPU Utilization (/proc/stat) "` and `" PSI & Load (/proc/pressure & /proc/loadavg) "`) that clipped borders below `47` cols and fixed 41+ character `RAM`/`Swap` gauge labels that truncated inside `50%` horizontal splits (`70..95` cols). Meanwhile, [`draw_network`](../apps/lidash/src/tui.rs) rendered an unwrapped initialization paragraph when `network == None` and a ~145-character top status bar that clipped `Routes` and `Sockets` health/drop counts on `80..120` col screens.

**Decision:**
1. Wrap the `CPU` and `PSI & Load` block titles in [`pick_fitting_title`](../apps/lidash/src/tui.rs) and apply width-checked candidate selection to `mem_label` / `swap_label` against each `Gauge`'s inner border width so percentage and available GiB remain visible inside split panes without fixed magic width cutoffs or dead branches.
2. Add `.wrap(Wrap { trim: true })` to `Tab::Network`'s `awaiting next sample` paragraph and extract [`format_network_summary_text`](../apps/lidash/src/tui.rs) + `availability_short_tag` using [`pick_fitting_title`](../apps/lidash/src/tui.rs) across `width - 2` inner columns (progressing cleanly from full verbose status to compact drop counts, compact status tags, `ns:<name> (<inode>) │ Focus[s]`, `ns:<name> │ Focus[s]`, and `Focus[s]`).
3. Expand [`cpu_mem_and_network_panels_adapt_titles_gauges_and_summary_cleanly`](../apps/lidash/src/tui.rs) to cover all 6 `SourceAvailability` short tags, `100`/`70`/`35`-col `Tab 2` layouts, `35`-col wrapped network loading text, and `180`/`150`/`80`/`60`/`35`-col network summary formatting with `"current"` + 10-digit inode and `Interfaces` focus.

**Alternatives:** Wrapping the 1-row `Network Diagnostics Status` bar across multiple vertical lines would consume panel rows needed for `Interfaces`, `Routes`, and `Sockets` on `20..24`-row terminals.

**Migration / limits:** Minimum TUI dimensions remain `35x10`; `#![forbid(unsafe_code)]`, read-only operation, and existing `"Focus[s]: ..."` / namespace inode contracts remain unchanged.

## ADR-049 — Responsive `Routes` and `Sockets` table layouts in `Tab 3` (`Network`) (2026-12-18)

**Status:** implemented in Task AG-33.

**Context:** On `Tab 3` (`Network`), the `Interfaces` panel adapted responsively across width tiers, whereas [`draw_network`](../apps/lidash/src/tui.rs) still rendered `Routes` (`[40%, 30%, 18%, 12%]`) and `Sockets` (`[Length(6), 32%, 32%, 18%, Length(12)]`) with fixed column counts and over-constrained percentage widths—truncating IPv6 prefixes, `wlp0s20f3` interface names, and bracketed IPv6 endpoints (`[::1]:51234`, `[2001:db8::1]:443`) on `35`-to-`80`-column terminals while leaving slack on wide screens.

**Decision:**
1. Make `Routes` adapt across width tiers: `route_area.width >= 52` shows `Destination`, `Gateway`, `Iface` (`Length(15)` at `>= 68`, `Length(11)` at `52..68`), and `Metric` (`Length(6)`) with `[Fill(3), Fill(2)]` route/gateway widths; `< 52` (including `80`-col side-by-side splits) omits `Metric` and uses `Length(9)` for `Iface` while retaining `Metric` in `Enter` detail.
2. Make `Sockets` adapt across 3 tiers with `Length(5)` for `Proto`: `>= 76` shows 5 columns (`Proto`, `Local`, `Remote`, `State`, `Inode`) using `Fill(1)` for both endpoints; `50..76` merges endpoints (`{local} -> {remote}`) with `State` (`Length(11)`) and `Inode`; `< 50` omits `Inode` (retained in `Enter` detail) while preserving `Length(11)` for full `"established"`/`"close_wait"` states and endpoint previews down to `35` columns.
3. Add [`network_routes_and_sockets_adapt_columns_responsively`](../apps/lidash/src/tui.rs) testing `120`, `80`, `76`/`75`, `64`, `52`/`51`, `50`/`49`, and `35`-column layouts with IPv6 routes (`2001:db8::/48`) and bracketed IPv6 TCP sockets.

**Alternatives:** Retaining 5 static percentage columns in `Sockets` or 4 in `Routes` forces mid-address clipping on `35..80` columns while wasting `Fill` room on `120+` columns.

**Migration / limits:** `Tab 3` summary bar, `s`/`S` section focus, and `Enter` detail modals remain unchanged; `#![forbid(unsafe_code)]` and read-only guarantees hold.

## ADR-050 — Shared CLI network text formatters and unified socket endpoint alignment (2026-12-18)

**Status:** implemented in Task AG-34.

**Context:** In [`output.rs`](../apps/lidash/src/output.rs), `routes_text`, `interfaces_text`, `sockets_text`, and `network_text` duplicated namespace, route, interface, and socket record formatting logic across `routes`, `interfaces`, `sockets`, `network`, and `export`, risking CLI output drift. In addition, `sockets_text` and `network_text` formatted socket endpoints as `"{:<4} {}{:<16} state:{}{}"`—leaving local endpoints unpadded while padding only the remote suffix to 16 columns, producing uneven alignment between listening and connected sockets.

**Decision:**
1. Extract shared helpers `namespace_suffix`, `write_route_line`, `write_interface_line`, and `write_socket_line` in [`output.rs`](../apps/lidash/src/output.rs) and reuse them across `routes_text`, `interfaces_text`, `sockets_text`, and `network_text` (and transitively `export_text`).
2. Format socket endpoints as `"{:<4} {endpoints:<36} state:{}{ino_text}"` in `write_socket_line` for consistent column alignment across listening and connected sockets while keeping an explicit space before `state:` for any endpoint length.
3. Add [`socket_and_network_text_separate_state_for_long_endpoints_and_share_helpers`](../apps/lidash/src/output.rs) verifying full listen line alignment, connected IPv4 and full-length IPv6 sockets, optional `None` fields (namespace inode, socket inode, route gateway/metric, interface idx/mtu/speed), SADR `from <src>/<len>`, single-table parity, and `export_text` delegation.

**Alternatives:** Maintaining separate per-command loops preserves duplication and invites drift between single-table and consolidated CLI outputs.

**Migration / limits:** JSON schemas (`0.1`) remain unchanged; whitespace padding before `state:` shifted to a unified 36-column `endpoints` field (while `ino:<ino>` remains optional when `inode` is `None`); `#![forbid(unsafe_code)]` and read-only guarantees hold.

## ADR-051 — Collector truthfulness fixes from live-host audit (2026-12-20)

**Status:** implemented on branch `fix-collector-truthfulness`, pending review.

**Context:** A live Linux run plus code audit found four cases where collected data was wrong or a whole table failed: the kernel prints `remote_address` (not `rem_address`) in `/proc/net/tcp6` and `/proc/net/udp6`, so both IPv6 socket tables reported a malformed header; the network-namespace inode came from the procfs symlink's own inode instead of the `net:[...]` link target; bound UDP sockets (kernel state 7) were reported `closed` instead of unconnected; and IPv4 route metrics at or above 2^31, printed by the kernel as signed decimal, failed to parse and dropped the whole IPv4 route table.

**Decision:** Accept both header spellings, read the namespace inode from the link target, map socket state per protocol with a new `unconnected` state for UDP, and reinterpret the signed route metric bits as `u32`. Fixtures now use the real kernel IPv6 header spelling.

**Migration / limits:** Socket JSON gains the `unconnected` state value for bound UDP sockets that previously reported `closed`; schemas stay `0.1`. Read-only and `#![forbid(unsafe_code)]` guarantees hold.


## ADR-052 — Collector truthfulness fixes from live-host audit (2026-12-20)

**Status:** implemented on branch `fix-collector-truthfulness`, pending review.

**Context:** A live Linux run plus code audit found four cases where collected data was wrong or a whole table failed: the kernel prints `remote_address` (not `rem_address`) in `/proc/net/tcp6` and `/proc/net/udp6`, so both IPv6 socket tables reported a malformed header; the network-namespace inode came from the procfs symlink's own inode instead of the `net:[...]` link target; bound UDP sockets (kernel state 7) were reported `closed` instead of unconnected; and IPv4 route metrics at or above 2^31, printed by the kernel as signed decimal, failed to parse and dropped the whole IPv4 route table.

**Decision:** Accept both header spellings, read the namespace inode from the link target, map socket state per protocol with a new `unconnected` state for UDP, and reinterpret the signed route metric bits as `u32`. Fixtures now use the real kernel IPv6 header spelling.

**Migration / limits:** Socket JSON gains the `unconnected` state value for bound UDP sockets that previously reported `closed`; schemas stay `0.1`. Read-only and `#![forbid(unsafe_code)]` guarantees hold.

## ADR-053 — Per-interface degradation and IPoIB addresses (2026-12-20)

**Status:** prepared as a patch on top of `fix-collector-truthfulness`, pending review.

**Context:** One bad interface (invalid name, bad MTU/ifindex/MAC/flags, unreadable attribute, or a fixture symlink escaping the root) failed the whole interface report, and 20-octet IPoIB/InfiniBand hardware addresses (59 chars) exceeded the 32-char MAC limit, so an IPoIB host lost all interface data.

**Decision:** Raise `MAX_MAC_ADDRESS_CHARS` to 59 and validate hardware addresses as colon-separated hex octets. In the interface collector, count each bad entry in `dropped_interfaces` and keep collecting the rest; hidden (`.`-prefixed) and non-UTF8 names count as dropped too. A missing or unreadable `class/net` directory still fails the whole source.

**Migration / limits:** Schemas stay `0.1`; `dropped_interfaces` now also counts invalid or unreadable entries, not only capacity drops. IPoIB support is fixture-proven only; no InfiniBand hardware was available. Read-only and `#![forbid(unsafe_code)]` guarantees hold.


## ADR-054 — Fixture roots never mix with live data (2026-12-21)

**Status:** implemented on branch `fix-root-provenance`, pending review.

**Context:** Giving only `--sys-root` labeled the report `fixture` while proc data still came from live `/proc`, so a fixture report silently contained live host data.

**Decision:** When only one fixture root is given, the other root is derived inside the fixture (sibling `<root>/proc` + `<root>/sys`, or nested); live `/proc` and `/sys` are never mixed into a fixture report. Help text states this.

**Migration / limits:** Explicitly passing both roots is unchanged. A lone root with no derivable sibling reads from itself, so missing sources report typed `unsupported` instead of live values.


## ADR-055 — Paused TUI keeps collecting into history (2026-12-21)

**Status:** implemented on branch `fix-paused-history`, pending review.

**Context:** While paused, the TUI never consumed the worker mailbox, so samples collected during a pause were replaced in the mailbox and lost; history replay could not step through them, and pausing before the first sample left the screen blank.

**Decision:** Always consume the mailbox into bounded history; `push_update` pins the viewed sample while paused, and the first sample after an early pause is pinned and shown.

**Migration / limits:** Displayed values still do not change while paused; only retained history grows, bounded as before.


## ADR-056 — Atomic private export bundles (2026-12-21)

**Status:** implemented on branch `fix-export-safety`, pending review.

**Context:** Export truncated the destination in place with umask permissions, so a failure destroyed the previous bundle and socket/route metadata could be world-readable; a bad output path was only found after sampling and sleeping.

**Decision:** Preflight the destination before sampling, write a `0600` temp file in the same directory, flush and sync, then rename over the destination.

**Migration / limits:** Bundle contents and format are unchanged; only file replacement and permissions change.


## ADR-057 — Review fixes for export, fixture, interfaces (2026-12-21)

**Status:** implemented on branch `fix-review-findings`, pending review.

**Context:** Review of the previous five slices found: the export temp name was predictable and followed symlinks, defeating atomicity and `0600`; `--proc-root /proc` alone still derived live `/sys` into a fixture report; and interfaces reported `Available` even when every interface was dropped.

**Decision:** Export uses an unpredictable `create_new` temp file and syncs the directory after rename. Fixture derivation rejects candidates resolving to live `/proc` or `/sys`. All-interfaces-dropped reports `temporarily_unavailable` with the drop count.

**Migration / limits:** No format changes; only failure behavior becomes truthful.


## ADR-058 — Live eBPF reports unsupported until a loader exists (2026-12-23)

**Status:** implemented on branch `fix-ebpf-truthfulness`, pending review.

**Context:** The live eBPF path only probed BTF and privilege, then reported `Available` with zero events forever. No BPF loader exists yet, so that claimed capture that never happens.

**Decision:** A passing capability probe now reports `unsupported` with the reason that the live loader is not implemented yet. Missing BTF and missing privilege keep their typed reasons; mock/fixture events are unchanged.

**Migration / limits:** When a real loader lands, this status becomes `Available` only while programs are actually attached.


## ADR-059 — Unsupported flags are rejected, not ignored (2026-12-24)

**Status:** implemented on branch `fix-ignored-flags`, pending review.

**Context:** `--ebpf` and `--interval-ms` were silently ignored by commands that cannot honor them, so a user could believe eBPF was on or sampling was slower when neither was true.

**Decision:** `--ebpf` is accepted only by `ebpf` and `tui`; `--interval-ms` only by `snapshot`, `doctor`, `export`, and `tui`. Other combinations fail with exit 2 and a clear message. Help lists the supported commands.

**Migration / limits:** Previously ignored flag combinations now error instead of running.


## ADR-060 — Installer downloads the real release archives (2026-12-24)

**Status:** implemented on branch `fix-installer-assets`, pending review.

**Context:** The installer requested `lidb-x86_64` and `SHA256SUMS.txt`, which no release publishes, so installation failed with 404. Releases publish `lidb-v<version>-linux-<arch>.tar.gz` with a per-archive `.sha256`. The script also ended with a stray `EOF` token that errored after a successful install.

**Decision:** The installer builds the real archive name from the tag, verifies the per-archive checksum, extracts `bin/lidash`, and installs it. PACKAGING.md documents the real assets.

**Migration / limits:** Same install locations and options; only the downloaded asset changes.


## ADR-061 — Exit 1 means nothing usable, for every command (2026-12-24)

**Status:** implemented on branch `fix-exit-codes`, pending review.

**Context:** Help promised exit 1 for "no available metrics", but only doctor and export returned it; snapshot, routes, interfaces, sockets, network, and ebpf exited 0 with everything unavailable.

**Decision:** Every data command exits 1 when nothing usable was collected (all its sources unavailable) and 0 when at least one source is available, degraded included. Export exits 1 only when both the snapshot and network parts are unusable.

**Migration / limits:** Scripts checking `$?` now see failures they previously missed; output content is unchanged.


## ADR-062 — Route and socket caps are shared fairly (2026-12-25)

**Status:** implemented on branch `fix-cap-starvation`, pending review.

**Context:** Tables merged in fixed order, so a full IPv4 route table filled the 1024 cap and the IPv6 default route was dropped; a full TCP IPv4 table likewise starved the other socket tables.

**Decision:** Route families and socket tables merge round-robin into the shared cap. Every available source keeps a fair share; dropped counts still report the overflow.

**Migration / limits:** Record order interleaves sources instead of grouping by family/table.


## ADR-063 — Untrusted text is escaped in text output (2026-12-25)

**Status:** implemented on branch `fix-output-escapes`, pending review.

**Context:** Collected fields already reject control characters, but user-supplied text echoed back (unknown arguments, error messages, export paths) could carry terminal escape sequences into the user's terminal.

**Decision:** A single `escape_text` helper renders control characters as `\u{..}` in argument errors, runtime errors, and the export confirmation path. JSON output is unchanged (serde already escapes).

**Migration / limits:** Control characters in echoed text now show escaped instead of acting on the terminal.


## ADR-064 — Worker interval is a period, ages are honest (2026-12-25)

**Status:** implemented on branch `fix-worker-truthfulness`, pending review.

**Context:** The TUI worker slept the full interval after each sample, so the real period drifted by the collection time; batches were stamped at completion, under-reporting age; skipped counts accumulated forever; a zero interval was accepted.

**Decision:** The interval is the period between batch starts (wait is interval minus elapsed). Batches stamp collection start. Skipped counts reset when an update is taken. Zero interval is rejected.

**Migration / limits:** Refresh cadence matches the documented interval; displayed ages include collection time.


## ADR-065 — Export never replaces special files (2026-12-25)

**Status:** implemented on branch `fix-export-destination`, pending review.

**Context:** Adversarial testing found `export --output` silently replaced special files (device nodes, FIFO, symlink, hardlink) with a regular `0600` bundle via the atomic rename and reported success; as root that can destroy a device node such as `/dev/null`, and `/dev/full` exited 0 instead of erroring.

**Decision:** Export preflight refuses an existing destination that is not a plain regular file with a single link, before sampling, and re-checks right before the rename. A new file and a plain regular overwrite keep the atomic `0600` behavior.

**Migration / limits:** Exporting onto a symlink or hardlink now errors with exit 2 instead of replacing it; export to a real path instead. A swap in the instant between the final check and the rename is still possible.


## ADR-066 — CLI contract: pipes, flag values, help (2026-12-26)

**Status:** implemented on branch `fix-cli-contract`, pending review.

**Context:** Adversarial testing found broken pipe masking real exit codes and lost export bundles, flag-like tokens consumed as paths (`export --output --json` created a file named `--json`), stderr write failure panicking with exit 101, and `--help`/`--version` swallowing later arguments.

**Decision:** Output is buffered so the exit code is known before writing; broken pipe preserves a nonzero code, fails a lost stdout export bundle with exit 2, and stays success for ordinary truncated output. Path options reject flag-like values. Help/version take no command or options and validate the whole argv. Stderr writes never panic.

**Migration / limits:** `lidash --help extra` and `export --output --json` now error instead of silently succeeding.


## ADR-067 — Hostile input bounds (2026-12-26)

**Status:** implemented on branch `fix-hostile-inputs`, pending review.

**Context:** Adversarial testing found 1-octet MACs and MTU 0 accepted as fact, a `/proc/net/dev` with over 64 interfaces killing the whole network source, and thousands of sysfs interfaces fully read before the cap applied.

**Decision:** MAC addresses need 6 to 20 octets. MTU must be a positive plain integer. Device tables keep the first devices instead of failing whole. Interface name collection is bounded and record reads stop at the cap; the rest are counted as dropped.

**Migration / limits:** Interfaces with a short MAC or zero MTU are now dropped and counted, not reported.


## ADR-068 — Self-update command (2026-12-26)

**Status:** implemented on branch `add-update-command`, pending review.

**Context:** Updating meant re-running the install script by hand.

**Decision:** `lidash update` (also `--update`/`-update`) finds the latest GitHub release, downloads the archive for this architecture with system `curl`, verifies its SHA-256, and atomically replaces the running binary. No network code or new dependency enters the binary; `curl`, `tar`, and `sha256sum` must exist. This is the one command that writes outside export and the one that uses the network, only when asked.

**Migration / limits:** Needs write permission on the binary path; a checksum mismatch aborts before replacing anything.
