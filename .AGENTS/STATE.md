# Current implementation state

**Verified implementation snapshot:** 2026-12-15, `main` at commit `2af605f` (`v0.0.28`), integrating the completed Phase 2 (Networking Diagnostics), Phase 3 (Terminal & Evidence Usability), Phase 4 (Optional read-only eBPF instrumentation, PR #64), Phase 5 (Public release hardening, packaging guide, standalone installer script, support matrix, license SBOM, PR #66), dependency updates (PR #42 `serde_json 1.0.154`, PR #84 `serde_json 1.0.157`, PR #37 `unicode-segmentation 1.13.3`, PR #69 `crossterm 0.29.0` and `signal-hook 0.4.6`), interactive eBPF socket lifecycle dashboard tab (PR #70), installer tag discovery hardening (PR #71), interactive Network tab socket table scrolling (PR #72), universal detail modal view across tabs (PR #73), live interface bandwidth rates (PR #74), CPU/memory subsystem deep-dive inspector modal with uptime formatting (PR #75, release v0.0.18), tab-aware navigation with routing table inspection (PR #76, release v0.0.19), interactive real-time search and substring filtering (`/`) across Metrics/Sockets/eBPF (PR #77, release v0.0.20), live block-device `Disk I/O` panel & inspector on Tab 2 (PR #79, release v0.0.21), universal `/` substring filtering on Tab 2 `Disk I/O` plus `install.sh` fallback hardening (PR #80, release v0.0.22), end-to-end Tab 3 Network filtering with border-safe titles and `height - 3` table ranges (PR #81, release v0.0.23), live interface `Speed` & `Err/Drop` health columns on Tab 3 (PR #82, release v0.0.24), interactive `s`/`S` section focus & independent Network panel scrolling on Tab 3 (PR #83, release v0.0.25), `serde_json` bump (PR #84, release v0.0.26), root `README.md` updates (`96c0783`, release v0.0.27), and section-aware Tab 3 `Enter` detail modals & `n`/`p` stepping (PR #86, release v0.0.28). Maintainer-approved updates applied: configured GitHub repository description and topics and promoted `v0.0.1`..`v0.0.28` from `Pre-release` to full GitHub Releases (`v0.0.28` `Latest`) without altering tags; Task AG-28 (`agent/antigravity/ag-28-release-latest-policy`) updates `.github/workflows/release.yml`, `docs/CI_CD.md`, and tests so future verified releases publish directly as `Latest` (`v0.0.29`).

| Field | Value |
| --- | --- |
| Active roadmap delivery | Completed all roadmap phases (Phase 0, 1, 2, 3, 4, and 5) on `main` |
| Status | All roadmap phases verified via native CI / CodeQL and squashed into `main` (`2af605f`, `v0.0.28`); Task AG-28 implemented on feature branch `agent/antigravity/ag-28-release-latest-policy` awaiting independent review and PR CI |
| Application code present | YES: `lidb-core`, `lidb-collect`, `lidb-protocol`, and `apps/lidash` fully runnable |
| Collector / terminal / headless runnable | YES, tested across unprivileged local Linux and Windows environments |
| Observations | CPU, memory, swap, load, uptime, disk stats; interfaces (with live RX/TX rates, `Speed`, and `Err/Drop` health telemetry), network namespaces, IPv4/IPv6 routes, TCP/UDP sockets, optional read-only TCP lifecycle instrumentation (`EbpfReport`), interactive TUI eBPF tab, scrollable Network `Interfaces` / `Routes` / `Sockets` panels (`s`/`S`), section-aware detail modal inspectors across all tabs, formatted uptime durations, active routing table inspector, tab-aware scrolling, live `/proc/diskstats` block-device `Disk I/O` panel/inspector on Tab 2, and end-to-end `/` substring filtering with border-safe titles across Metrics, Disk I/O, Network, and eBPF on `main` (`2af605f`); Task AG-28 configures repository description/topics, promotes `v0.0.1`..`v0.0.28` to full Releases, and switches `release.yml` to publish future `0.x.y` releases as `Latest` |
| Data contract | Snapshot JSON 0.1, NetworkReport schema 0.1, SocketReport schema 0.1, InterfaceReport schema 0.1, EvidenceExport schema 0.1, EbpfReport schema 0.1 |
| Privacy constraints | Strict read-only procfs/sysfs/eBPF tracepoints; zero packet payloads, zero decrypted TLS, zero environment variables, zero process arguments, zero secrets (Rule R07) |
| Native architecture evidence | Native x86_64 and aarch64 CI passed on all PRs merged through `2af605f` (`139` tests on `main`); Task AG-28 verified locally on Windows host (`139` Rust tests + `24` CI tests) plus `x86_64`/`aarch64` cross-target `clippy`, with Linux CI/CodeQL pending PR run |
| Runtime privileges / services | Read-only local process; no elevated privileges, daemon, listener or outbound runtime connection |
| Release state | Clean patch-only release versioning (0.0.1+): releases v0.0.1 through v0.0.28 promoted to full GitHub Releases (`v0.0.28` `Latest`) with verified cross-architecture binaries; Task AG-28 PR targets `v0.0.29` |
| Review / tests | Task AG-28 branch: `cargo fmt --all -- --check` pass, `clippy` (Windows host + `x86_64`/`aarch64` Linux targets) 0 warnings, 139 Rust workspace tests passing, 184 Markdown links verified, 24 CI Python tests passing, independent static code review (`995dfe5e`) resolved cleanly (Windows host; native Linux CI & CodeQL pending PR) |
| Current next action | Open PR (`ci(release): ...`), pass GitHub Actions CI & CodeQL, squash-merge into `main`, and publish `v0.0.29` |
| Remaining limits | Bounded history ring buffer capped at 120 samples (~700 KB RAM); route cache bounded at 2048 records; socket tables bounded at 2048 entries; eBPF event queue bounded at 2048 entries |

## Public scope

The maintainer authorized a general Linux diagnostic product and completion of Core and Networking Diagnostics. [ADR-021](../docs/DECISIONS.md) records that direction. Active vendor-specific, model-serving and distributed-cluster plans and skills were removed. Historical worklogs are preserved.

## Phase exit ledger

- [x] P0 — core foundations: implementation merged in PR #25
- [x] P1 — useful Linux baseline: implementation merged in PR #25 and #34
- [x] P2 — networking diagnostics: PRs #46, #48, #52, #54, #56, #58 merged into `main`
- [x] P3 — terminal and evidence usability: PR #60 (export, bounded history, ASCII banner) merged into `main`
- [x] P4 — optional deeper instrumentation: PR #64 (safe eBPF CO-RE tcp lifecycle, capability fallback, CLI integration) merged into `main`
- [x] P5 — public release hardening: PR #66 (standalone installer script, packaging guide, support matrix, license SBOM, test suite) merged into `main`

Completed slices and test evidence do not by themselves approve a whole phase or public release. Update this ledger after integration with reviewed commits, environments and acceptance evidence.
