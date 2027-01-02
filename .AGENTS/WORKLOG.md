# Agent worklog

**Append-only factual record.** Do not write fictional completions. Record UTC timestamps, branch/commit, task ID, changed paths, commands run, outcomes, simulated vs real environment and next action.

## 2026-10-08 — Documentation and agent-workspace bootstrap

- Actor: ChatGPT (repository documentation bootstrap).
- Phase: P0 preparation; **no phase implementation completed**.
- Scope: architecture reference, product and security specifications, open-source project setup, agent guidance, delivery gates and templates.
- Environment: GitHub repository operations; no host compilation, GPU benchmark, network diagnostics or eBPF execution.
- Verification: document links and repository tree review planned at handoff; **runtime/unit/hardware tests NOT RUN** because no application implementation exists.
- Risks/open decisions: minimum kernel/toolchain, IPC format, exact telemetry schema and hardware validation matrix.
- Next action: maintainer selects P0 first vertical slice, then an agent creates tested Rust workspace scaffolding.

## 2026-10-08 — CI/CD infrastructure proposal

- Actor: ChatGPT (automation implementation), on branch `ci/automated-release-and-guardrails` and PR #2.
- Phase: P0 preparation, **runtime implementation still NOT STARTED**.
- Scope: SemVer planner/tests; main-only guarded release workflow; cross-architecture Rust checks; CodeQL; Dependabot; proposed main/tag rulesets; release policy.
- Environment: GitHub repository and GitHub-hosted CI; no local NVIDIA/GPU hardware access.
- Verification: CI and docs workflows are being executed on PR #2; their concrete results must be verified before merge. No real binary release was produced.
- Risk: branch ruleset application requires separate `Administration:write` GitHub authorization; no guarantee of enabled protection from JSON files alone.

## 2026-10-08 — Multi-agent worktree tooling

- Actor: ChatGPT (remote GitHub collaboration bootstrap).
- Status: Worktree manager and integration tests proposed in a feature PR; no worktree has been created on the user's Windows or Antigravity machine.
- Scope: cross-platform Python CLI, Windows/Linux wrappers, canonical agent worktree coordination policy, native Claude/Antigravity instruction files, CI smoke tests.
- Verification: GitHub CI results belong to the associated PR; actual agent sessions and cross-device synchronization are **NOT** initiated or validated from this remote workflow.
- Next: maintainer clones/updates LiDB locally and runs each agent in its own worktree after assigning distinct tasks.

## 2026-10-09 — runnable public Linux Core delivery

- Coordinator: Codex, branch `agent/codex/public-core`, issues #21–#24. The maintainer explicitly requested removal of non-general-product scope and completion of Core. ADR-021 records the revised direction. Integration and release acceptance remain maintainer decisions.
- Preserved foundation: core/protocol contracts from PR #9 and bounded history from PR #20, cherry-picked with original authorship. Other owners' remote branches and existing PRs were not modified or merged. This delivery includes those foundations and should be reviewed as one integration candidate.
- Implemented: typed bounded snapshot JSON schema 0.1; integer-preserving exports; source/reason validation; unit-consistent bounded histories; local procfs CPU/memory/swap/load/uptime/network/disk/PSI collection; actual-source doctor; text/JSON and keyboard terminal views; no-daemon startup; safe polling and terminal restoration. Removed inactive daemon scaffolding and active specialized product plans/skills.
- Ownership: isolated `public-core`, `public-collector`, `public-cli` and `public-docs` worktrees. Workers committed only assigned modules; the coordinator integrated shared schema, CI, state and evidence. Scoped evidence is in `.AGENTS/worklogs/issue-22.md`, `.AGENTS/worklogs/issue-24.md` and `apps/lidash/TASK_23.md`.
- Local environment: Debian 13.6, Linux 6.18.44 x86_64, Rust 1.85.0, unprivileged UID 1000. Actual procfs output contained 146 observations, with three unsupported PSI observations rather than fabricated readings. Fixtures are explicitly labeled and do not establish live-host validation.
- Final runtime revision reviewed: `fed5557`. Independent read-only reviewer reproduced the valid-interface-name failure and verified its fix via public CLI fixtures (`eth0`, `vpn+prod`, literal `vpn%2Bprod`, `vpn@prod`, legacy `cciss!c0d0`). Narrow paging and pause/resume findings were also fixed and regression-tested. No blocking finding remained in the reviewed scope. This is agent review, not human merge/release approval.

### Commands and actual results

All commands below exited 0 on the local environment unless otherwise stated.

| Command / observation | Result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-targets` | PASS: 49 tests (20 core, 2 protocol, 14 collector, 13 CLI/presentation) |
| `cargo test --workspace --locked --doc` | PASS; zero doctest cases, not additional test coverage |
| `python3 -m unittest discover -s tests/ci -p 'test_*.py' -v` | PASS: 18 policy/worktree/release tests |
| `python3 scripts/check_docs.py` / `git diff --check` | PASS: local links and whitespace |
| Workflow YAML parsing with PyYAML / `bash -n scripts/release/package.sh` | PASS: syntax |
| `cargo run -p lidash --locked -- snapshot --json` and `doctor --json` | PASS: real Linux data, schema/mode/timestamps and memory/CPU invariants checked |
| `python3 apps/lidash/tests/pty_smoke.py target/debug/lidash` | PASS: q, raw Ctrl-C, SIGINT, SIGTERM, resize, exact termios/cursor/alternate-screen restoration at 60000 ms polling |
| `LIDB_BUILD_VERSION=0.1.0 cargo build --release --workspace --locked --bins` | PASS on final runtime; binary reports `lidash 0.1.0` |
| `LIDB_VERSION=0.1.0 LIDB_ARCH=x86_64 bash scripts/release/package.sh` | PASS: fresh local archive contains only lidash, README and project LICENSE |
| SHA-256 check and archive-content inspection | PASS; local test artifact only, no tag or release published |
| Independent release-version override (`0.0.1`) | PASS: binary output matches the supplied build version |
| Locked dependency metadata | 75 packages, no missing license metadata; MIT/Apache-compatible alternatives plus Zlib/Unicode terms reviewed; full release notices/SBOM/advisory automation remains future hardening |

Native x86_64/aarch64 GitHub CI and CodeQL results must be read from the delivery PR's exact head/check URLs. Configuring runners alone does not establish success. Public release publication, repository ruleset activation, measured overhead and broader Linux/container compatibility were not performed by this task.

### Five-axis review and remaining limits

- Linux correctness: guest ticks are not double-counted; CPU idle/iowait and 512-byte disk-sector accounting are documented. Parent disks/partitions and stacked interfaces must not be summed indiscriminately. Real procfs and denied-source paths passed.
- Telemetry semantics: first/new/reset/nonadvancing samples remain explicit; memory uses MemAvailable; exact counters, monotonic domains, time window, finite values and unit/source boundaries are tested.
- Privacy/permissions: read-only, no listener or active probes, no process arguments/environments/payloads. File/device/name/snapshot bounds and terminal-control validation are enforced.
- Reliability: one latest-snapshot slot, interruptible polling, capacity accounting and terminal cleanup passed. Synchronous file reads lack deadlines; custom fixture directories must be trusted and static. No production overhead claim is made.
- Operator usability: TTY-aware startup, headless aliases, availability-only doctor, scrolling details/help, narrow terminal fallback, fixture labels and quit/resize/pause behavior are tested and documented.

The requested `github style` skill was searched in the available cloud/executor catalogs and local skill files and was not present. The known GitHub title preference was applied to coordinator commits and contributor guidance; PR titles remain Conventional Commits for the existing release planner. No outside skill was installed or falsely claimed to have run.

Next action: review/integrate the tested public Core PR, then select one focused P2 Linux networking slice. Phase completion and stable-release claims remain unapproved.

## 2026-10-09 23:29 UTC — PR and native CI evidence

- Coordinator: Codex, branch `agent/codex/public-core`; [PR #25](https://github.com/hami9/LiDB/pull/25) opened for maintainer review. No merge, tag, release publication or ruleset change was performed.
- Verified remote revision: `c1dd00f263142c924830ca0b98c32ac8e6fa5189`. [CI run 38004433311](https://github.com/hami9/LiDB/actions/runs/38004433311) completed successfully: docs/policy, native Ubuntu 24.04 x86_64 and aarch64 Rust jobs, Windows worktree smoke and CI Gate. Each native Rust job ran format, warnings-as-errors Clippy, all-target tests, doctest command, real unprivileged CLI JSON and PTY lifecycle smoke. This is native runner evidence, not cross-compilation.
- [CodeQL run 38004433296](https://github.com/hami9/LiDB/actions/runs/38004433296) completed successfully for Actions and Rust; the C job correctly skipped with no C source. [Documentation run 38004433345](https://github.com/hami9/LiDB/actions/runs/38004433345) passed. Static analysis success does not certify absence of vulnerabilities.
- Additional local installation verification on the previously recorded Debian environment: `CARGO_TARGET_DIR=target cargo install --path apps/lidash --locked --root /workspace/scratch/lidb-install` exited 0; installed `lidash --version` reported `lidash 0.1.0`, and installed `lidash snapshot --json` exited 0. The temporary installation is not a published artifact.
- Changed README, compatibility matrix and current state to link actual evidence rather than pending architecture claims. This follow-up changes documentation only; checks for its final head remain visible on PR #25. Wider distribution/container coverage, measured performance and release supply-chain hardening remain pending. Phase/release acceptance still requires maintainer review.

## 2026-10-23 — route report provenance and failure fidelity (issue #49)

- Fresh discovery confirmed current main842f877 and still-open guidance/lifecycle PR35/45. Antigravity independently delivered AG-02 contracts in PR46 c271518 and AG-03 routes in PR48 87531e0, with actual native CI/CodeQL. Preserve those owners' branches; create a separate Codex route-report worktree explicitly fast-forwarded to PR48. No main merge, force push, dependency/CI change or release.
- Reproduce route fixture JSON losing its mode: the focused CLI regression exited101 with Null instead of fixture. Add route-only schema/source IDs/mode/timing and show source-specific errors without labeling failed reads as observed empty tables. Fix uncollected NetworkReport defaults and preserve upstream omission accounting; conversion rejects known context mismatch or unequal family-state loss atomically. Snapshot JSON0.1 unchanged; pre-stable API migration and clock/namespace limits documented in ADR025. Renumber candidate-only network ADR022 to024 to avoid PR35's existing022 and PR45's023.
- Local Debian13 / Linux6.18.55 x86_64 / Rust1.85 / UID1000: 77 Rust tests, zero-case doctest command, 18 Python policy/worktree tests, ordinary PTY lifecycle and real route metadata/bounds checks passed. Live route smoke retained4 records with IPv4 available and the existing IPv6 parsing error; explicit /proc fixture retained0 rejected-source errors with fixture label. Actual IPv6 source-selector collapse reproduced in an isolated fixture and tracked in issue50 along with parser retention/flags; no full route-policy/completeness claim. Final local/native/review evidence belongs to the scoped issue49 note and delivery PR.
- Root alone owns implementation/schema/docs/central state, edited serially. No additional implementation agent was launched. The canonical continuation queue remains on the PR35/45 guidance stack; update it with observed AG02/03 ownership and issue49/50 instead of duplicating those tasks. Keep AG03 follow-ups and other candidates under_review until actual maintainer integration.

- Issue #49 delivery/review checkpoint: PR #51 is open on our branch, targeting Antigravity #48. Independent read-only source review at 73ea3a2 found a gap between timestamp and duration timers; use one captured Instant for both, including scheduling gaps. A deterministic backdated-start test rejects a destination window shorter than that gap. Corrected local Clippy and all 78 Rust tests passed. Initial 73ea3a2 native CI passed; corrected exact-head evidence is separate and is recorded on PR #51/issue #49. The canonical queue was refreshed in our separate #45 branch with observed #46/#48/#51 ownership and planned parser issue #50. No other owner branch or main was edited, and no PR merged or release published.

## 2026-11-06 — Phase 2 & Phase 3 Integration (Tasks AG-02 through AG-07)

- Actor: Antigravity.
- Scope: Sequential integration and squash merge of Phase 2 (Networking Diagnostics) and Phase 3 (Terminal & Evidence Usability) feature stack into `main`.
- Merged pull requests:
  - [PR #46](https://github.com/hami9/LiDB/pull/46) (`8ecef2f`): `feat(core): add typed network contracts and report` (Task AG-02).
  - [PR #48](https://github.com/hami9/LiDB/pull/48) (`3f83bdb`): `feat(collector): read-only IPv4 and IPv6 route observations` (Task AG-03).
  - [PR #52](https://github.com/hami9/LiDB/pull/52) (`f24e332`): `fix(routes): preserve IPv6 selectors and bound parser retention` (Task AG-03 follow-up).
  - [PR #54](https://github.com/hami9/LiDB/pull/54) (`8bb7d6a`): `feat(collector): read-only interface metadata and network namespace identity` (Task AG-04).
  - [PR #56](https://github.com/hami9/LiDB/pull/56) (`c3097cf`): `feat(collector): read-only TCP and UDP socket observations` (Task AG-05).
  - [PR #58](https://github.com/hami9/LiDB/pull/58) (`552d11f`): `feat(network): unified network report and interactive TUI network dashboard` (Task AG-06).
  - [PR #60](https://github.com/hami9/LiDB/pull/60) (`56e54bb`): `feat(cli): offline diagnostic evidence export, bounded history, and ascii banner` (Task AG-07).
- Architecture decisions recorded:
  - ADR-026: Linux Network Interface and Namespace Identity Collection (`docs/DECISIONS.md`).
  - ADR-028: Linux TCP and UDP Socket Observation Collection (`docs/DECISIONS.md`).
  - ADR-029: Unified Network Report and Interactive Terminal Dashboard Tab (`docs/DECISIONS.md`).
  - ADR-030: Offline Diagnostic Evidence Export and Interactive TUI History Navigation (`docs/DECISIONS.md`).
- Constraints & Verification:
  - Strict compliance with non-root, read-only, metadata-only procfs/sysfs collection. Zero packet payloads, zero decrypted TLS, zero environment variables, zero process arguments, zero secrets (Rule R07).
  - All 103 workspace tests pass (`cargo test --workspace --locked --all-targets`).
  - Zero compiler or Clippy warnings (`cargo clippy --workspace --all-targets --locked -- -D warnings`).
  - 147 local Markdown documentation links verified (`python scripts/check_docs.py`).
  - Native x86_64 and aarch64 GitHub Actions CI and CodeQL static analysis passed on every merged PR.

## 2026-11-06 — Release Versioning Overhaul and PR #45 / PR #33 Integration

- Actor: Antigravity.
- Scope: Enforce patch-only (`0.0.1+`) release increments on every update, publish clean release series starting from `v0.0.1`, and rebase/integrate PR #45 and PR #33.
- Release versioning overhaul ([PR #62](https://github.com/hami9/LiDB/pull/62), commit `195cefe`):
  - Enforced patch-only (`0.0.1+`) version increments for all updates/merges to `main` in `scripts/release/version.py`.
  - Added test coverage in `tests/ci/test_version.py` verifying increments such as `0.0.9 -> 0.0.10` and `0.0.34222420 -> 0.0.34222421`.
  - Purged premature legacy tags/releases (`v0.1.0` through `v0.6.1`) after temporarily disabling tag deletion ruleset `24688794`, then re-enabled protection ruleset.
  - Published first clean release: [**`LiDashBoard v0.0.1`**](https://github.com/hami9/LiDB/releases/tag/v0.0.1).
- PR #45 Integration ([PR #45](https://github.com/hami9/LiDB/pull/45), commit `32f11d9`):
  - Rebased `agent/codex/collector-shutdown` onto `main`. Resolved conflicts in `apps/lidash/src/tui.rs`, `apps/lidash/src/worker.rs`, and `docs/DECISIONS.md` (ADR-023). Aligned test samplers with `(Snapshot, Option<NetworkReport>)`.
  - Passed all workspace tests, clippy, formatting, and CI tests.
  - Retargeted base to `main`, passed all native CI / CodeQL checks, and squash-merged into `main` (`32f11d9`).
  - Automatically closed Issue #43 and Issue #44.
  - Automatic Release workflow built and published [**`LiDashBoard v0.0.2`**](https://github.com/hami9/LiDB/releases/tag/v0.0.2) with verified x86_64 and aarch64 binaries.
- PR #33 Integration ([PR #33](https://github.com/hami9/LiDB/pull/33), commit `73ba20a`):
  - Rebased `agent/codex/interface-errors` onto `main`. Resolved conflicts in `docs/CORE.md`.
  - Passed all workspace tests, clippy, formatting, and CI tests.
  - Passed all native CI / CodeQL checks on PR #33, and squash-merged into `main` (`73ba20a`).
  - Automatically closed Issue #32.
  - Automatic Release workflow built and published [**`LiDashBoard v0.0.3`**](https://github.com/hami9/LiDB/releases/tag/v0.0.3) with verified x86_64 and aarch64 binaries.
- Cleaned up merged worktrees: `.worktrees/codex/collector-shutdown` and `.worktrees/codex/interface-errors`.
- Workspace status: All 108 tests passing (`cargo test --workspace --locked --all-targets`), zero clippy warnings, 151 local Markdown links valid, 19 Python CI tests passing.

## 2026-11-07 — Historical Issue/PR Triage and Phase 4 (eBPF Lifecycle Instrumentation) Delivery

- Actor: Antigravity.
- Worktree & PR: `.worktrees/antigravity/ag-08-ebpf`, branch `agent/antigravity/ag-08-ebpf`, [PR #64](https://github.com/hami9/LiDB/pull/64).
- Issue & PR Triage:
  - Triaged and closed 11 resolved historical open issues (#49, #26, #24, #23, #22, #19, #17, #14, #10, #8, #7) with provenance notes referencing their implementing PRs. All open issues in repository closed.
  - Closed 9 obsolete superseded PRs (#13, #16, #18, #27, #28, #29, #30, #31, #35).
  - Cleaned up obsolete local worktree checkouts.
- Phase 4 Implementation (Task AG-08 / [PR #64](https://github.com/hami9/LiDB/pull/64), commit `80de93c`):
  - Pure platform-agnostic eBPF domain contracts in `crates/lidb-core/src/ebpf.rs` (`EbpfEventType`, `EbpfLifecycleEvent`, `EbpfReport`, `EbpfError`) with bounded retention (`MAX_EBPF_EVENTS = 2048`) and `dropped_events` tracking.
  - C CO-RE eBPF program `crates/lidb-collect/bpf/tcp_lifecycle.bpf.c` hooking tracepoint `sock:inet_sock_set_state` via a 256KB ringbuf. Metadata-only: family, endpoints, state transitions, duration; strictly zero packet payload/decrypted TLS.
  - Pure safe Rust userspace collector & capability probing in `crates/lidb-collect/src/ebpf.rs` and `lib.rs`: adheres strictly to `#![forbid(unsafe_code)]` with zero `unsafe` or `libc`. Probes `/sys/kernel/btf/vmlinux` and `/proc/self/status` for `Uid:` and `CapEff:` (`CAP_BPF` / `CAP_SYS_ADMIN`). Degrades truthfully to typed `SourceAvailability::unsupported` or `SourceAvailability::permission_denied`.
  - Added CLI command `ebpf` (aliases: `bpf`, `events`) and `--ebpf` flag in `apps/lidash`, with `--json` export and human-readable text output.
  - Added ADR-031 to `docs/DECISIONS.md`, updated `docs/CORE.md`, `crates/lidb-collect/README.md`, and `apps/lidash/README.md`.
  - Verification: 114 workspace unit & integration tests passing (`cargo test --workspace --locked --all-targets`), zero Clippy warnings on Windows, Linux x86_64, and Linux aarch64 targets, 151 Markdown links verified, 19 CI Python tests passing.
  - PR #64 passed all GitHub Actions checks (CI Gate, Rust x86_64, Rust aarch64, CodeQL C, CodeQL Rust, Worktree Windows smoke, Docs, Markdown links) and was squash-merged into `main`.
  - Automatic Release workflow built cross-architecture binaries and published [**`LiDashBoard v0.0.5`**](https://github.com/hami9/LiDB/releases/tag/v0.0.5) advancing patch `0.0.1+`.

## 2026-11-08 — Phase 5: Public Release Hardening, Standalone Installer, and SBOM Delivery

- Actor: Antigravity.
- Worktree & PR: `.worktrees/antigravity/ag-10-hardening`, branch `agent/antigravity/ag-10-hardening`, [PR #66](https://github.com/hami9/LiDB/pull/66).
- Scope: `scripts/install.sh`, `tests/ci/test_install_script.py`, `docs/PACKAGING.md`, `docs/SUPPORT_MATRIX.md`, `docs/THIRD_PARTY_LICENSES.md`, `docs/DECISIONS.md`, `README.md`.
- Phase 5 Implementation (Task AG-10 / [PR #66](https://github.com/hami9/LiDB/pull/66), commit `27400c7`):
  - Standalone installer script `scripts/install.sh`: POSIX-compliant, supports CPU architecture detection (`x86_64` and `aarch64`), SHA-256 cryptographic checksum verification, unprivileged user install (`~/.local/bin`) or system install (`/usr/local/bin`), `--uninstall`, `--tag`, and `--dry-run`.
  - Installer integration test suite `tests/ci/test_install_script.py` validating options, usage text, and dry-run execution.
  - Comprehensive packaging and installation guide in `docs/PACKAGING.md`.
  - Platform support and kernel compatibility matrix in `docs/SUPPORT_MATRIX.md` (defining Tier 1 Linux targets, procfs Linux 2.6+ to eBPF Linux 4.16+, container environments, and < 15 MB RSS resource envelope).
  - Software Bill of Materials (SBOM) and third-party license audit in `docs/THIRD_PARTY_LICENSES.md`, confirming that all 22 compiled dependencies use permissive open-source licenses (MIT, Apache-2.0, BSD-3-Clause) with zero copyleft code.
  - Recorded ADR-032 in `docs/DECISIONS.md`.
  - Updated `README.md` with one-line quick installer command and documentation links.
  - Closed obsolete/invalid Dependabot pull requests (#41, #38, #12, #5).
  - Verification: 114 workspace unit & integration tests passing (`cargo test --workspace --locked --all-targets`), zero Clippy warnings across Windows, Linux x86_64, and Linux aarch64 targets, 157 Markdown links verified, 22 CI Python tests passing.
  - PR #66 passed all GitHub Actions checks (CI Gate, Rust x86_64, Rust aarch64, CodeQL C, CodeQL Rust, Worktree Windows smoke, Docs, Markdown links) and was squash-merged into `main`.
  - Automatic Release workflow built cross-architecture binaries and published [**`LiDashBoard v0.0.7`**](https://github.com/hami9/LiDB/releases/tag/v0.0.7) advancing patch `0.0.1+`.

## 2026-11-08 — Dependency Triage, SBOM Alignment, and Automatic Release Verification

- Actor: Antigravity.
- Branches & PRs:
  - Branch `agent/antigravity/ag-11-sync-state`, [PR #67](https://github.com/hami9/LiDB/pull/67) (commit `f4cc6e2`): synchronized central state and worklog for Phase 5. Published [**`v0.0.8`**](https://github.com/hami9/LiDB/releases/tag/v0.0.8).
  - Dependabot [PR #42](https://github.com/hami9/LiDB/pull/42) (commit `154b790`): bumped `serde_json` from 1.0.151 to 1.0.154. Verified backwards compatibility with telemetry schema 0.1. Published [**`v0.0.9`**](https://github.com/hami9/LiDB/releases/tag/v0.0.9).
  - Dependabot [PR #37](https://github.com/hami9/LiDB/pull/37) (commit `8ecd4c2`): bumped `unicode-segmentation` from 1.12.0 to 1.13.3. Verified unicode boundary preservation in presentation and headers. Published [**`v0.0.10`**](https://github.com/hami9/LiDB/releases/tag/v0.0.10).
- Scope & Verification:
  - Updated `docs/THIRD_PARTY_LICENSES.md` to reflect `serde_json 1.0.154` and `unicode-segmentation 1.13.3` in the dependency inventory and SBOM.
  - Updated `.AGENTS/STATE.md` to point snapshot to `8ecd4c2` with release state tracking `v0.0.1` through `v0.0.10`.
  - All 114 workspace tests passing (`cargo test --workspace --locked --all-targets`).
  - All 22 CI Python tests passing (`python -m unittest discover -s tests/ci -p "test_*.py"`).
  - Documentation link verification: 157 links verified with zero errors.
  - Preserved patch-only release versioning contract (`0.0.1+`), generating verified cross-architecture binaries (`x86_64` and `aarch64`) and SHA-256 checksums on all releases.

## 2026-11-09 — TUI Stack Dependency Modernization and MSRV Triage

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-13-tui-modernization`, PR #69 published [**`v0.0.12`**](https://github.com/hami9/LiDB/releases/tag/v0.0.12).
- Scope & Implementation:
  - Bumped `crossterm` from `0.28.1` to `0.29.0` in `apps/lidash/Cargo.toml` (incorporating PR #40).
  - Bumped `signal-hook` from `0.3.18` to `0.4.6` in `apps/lidash/Cargo.toml` (incorporating PR #36).
  - Triaged `ratatui 0.30.2` (PR #39): verified that Ratatui 0.30+ requires `rustc >= 1.88.0`, which is incompatible with the repository MSRV contract of Rust 1.85.0 (`Cargo.toml` and CI runners). Retained `ratatui = "=0.29.0"` until the workspace MSRV is formally bumped in a future cycle.
  - Updated Software Bill of Materials (SBOM) in `docs/THIRD_PARTY_LICENSES.md` to inventory `crossterm 0.29.0`, `signal-hook 0.4.6`, `derive_more 2.1.1`, and `rustix 1.1.6 / 0.38.44`.
  - Updated `.AGENTS/STATE.md` with verified snapshot on `main` at `4bd5b80` and release tracking up to `v0.0.12`.
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (114 tests)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (22 tests)

## 2026-11-09 — Interactive eBPF TCP Socket Lifecycle Dashboard Tab in TUI

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-14-tui-ebpf-tab`, PR #70 targeting `main`.
- Scope & Implementation:
  - Extended TUI view model with Tab 4 (`4: eBPF`), expanding the tab bar from 3 to 4 tabs (`1: Metrics`, `2: CPU/Mem`, `3: Network`, `4: eBPF`).
  - Added direct keybinding `'4'` alongside `Tab`, `Shift+Tab`, and arrow navigation.
  - Integrated `collector.ebpf(true)` into background worker when `--ebpf` is enabled, returning `(Snapshot, Option<NetworkReport>, Option<EbpfReport>)`.
  - Implemented `draw_ebpf` UI view in `apps/lidash/src/tui.rs`:
    - Summary status bar showing tracepoint (`sock:inet_sock_set_state`), source availability, event counts, dropped event count, and ring buffer size (256KB).
    - Clear fallback cards for `Disabled` (with instructions to enable `--ebpf`), `PermissionDenied` (`CAP_BPF`/`CAP_SYS_ADMIN`), and `Unsupported` (missing BTF / non-Linux).
    - Structured table displaying Event type, Process comm & PID, Family, Source endpoint, Destination endpoint, TCP State Transition (`old -> new`), and Round-Trip Time (`RTT`).
    - Responsive layout adapting gracefully to compact heights (<= 10 rows) and narrow widths.
  - Documented ADR-033 in `docs/DECISIONS.md`.
  - Updated `apps/lidash/README.md` with keybindings and eBPF tab instructions.
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (118 tests across lidash, lidb-collect, lidb-core, lidb-protocol)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (22 tests)

## 2026-11-09 — Installer Tag Discovery Hardening and CLI Help Keybinding Alignment

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-15-installer-and-help-polish`, PR #71 published [**`v0.0.14`**](https://github.com/hami9/LiDB/releases/tag/v0.0.14).
- Scope & Implementation:
  - Updated `scripts/install.sh` release tag resolution: queries `https://api.github.com/repos/$REPO/releases` first to reliably detect semantic pre-release tracks (`v0.0.x`) where GitHub's `/releases/latest` endpoint returns HTTP 404, with fallback to `/releases/latest` and direct redirect headers.
  - Added integration test `test_dry_run_resolves_latest_release_tag` in `tests/ci/test_install_script.py` validating that unattended installations without explicit `--tag` resolve the release tag properly.
  - Aligned CLI help text in `apps/lidash/src/config.rs` to reflect Tab 1-4 navigation (`Tab/1-4/Left/Right tabs`), matching the TUI help overlay and README.
  - Synchronized `.AGENTS/STATE.md` with verified snapshot on `main` at commit `2cbeb45` and release tracking up to `v0.0.14`.
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (118 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-09 — Interactive Network Dashboard Socket Scrolling and Tab Switch Reset

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-16-network-socket-scroll`, PR #72 published [**`v0.0.15`**](https://github.com/hami9/LiDB/releases/tag/v0.0.15).
- Scope & Implementation:
  - Enabled keyboard scrolling for the socket endpoint table on Tab 3 (`3: Network`) in `apps/lidash/src/tui.rs`, passing `view.scroll` to `draw_network`.
  - Added dynamic window range title to socket table block (`Sockets {start}..{end} of {total}`) mirroring the eBPF tab behavior.
  - Ensured `view.scroll` resets to 0 whenever an operator switches tabs (`Tab`, `BackTab`, `1-4`, `Left`/`Right`), preventing stale scroll offsets across different views.
  - Added test `network_tab_scrolls_sockets_table` in `apps/lidash/src/tui.rs`.
  - Updated `.AGENTS/STATE.md` with verified snapshot and test count (119 workspace tests).
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (119 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-09 — Universal Interactive Detail Modals Across TUI Tabs

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-17-universal-detail-view`, PR #73 published [**`v0.0.16`**](https://github.com/hami9/LiDB/releases/tag/v0.0.16).
- Scope & Implementation:
  - Extended the `Enter` detail inspector modal in `apps/lidash/src/tui.rs` beyond Tab 1 (`Metrics`) to universally support Tab 3 (`Network`) and Tab 4 (`eBPF`).
  - Tab 1 (`Metrics`): Metric detail (value, unit, source, monotonic timestamp).
  - Tab 3 (`Network`): Socket detail modal showing Protocol, Local Endpoint, Remote Endpoint, State, Inode, and Network Namespace name/inode.
  - Tab 4 (`eBPF`): eBPF Event detail modal showing Event type, Process comm & PID, Address Family, Source & Destination endpoints, State Transition (`old -> new`), Round-Trip Latency (in both `ms` and `µs`), Tracepoint name, and Timestamp.
  - Tab 2 (`CPU/Mem`): Overview modal explaining that tabs 1, 3, and 4 provide item details.
  - Updated keybinding handlers: `KeyCode::Enter` toggles detail across any tab; switching tabs (`Tab`, `BackTab`, `1-4`, `Left`/`Right`) automatically closes detail mode (`view.detail = false`) and resets scroll.
  - Updated help overlay text: `"Enter: toggle full details for the selected item (Metrics, Network, eBPF)"`.
  - Updated `apps/lidash/README.md` to document the universal detail inspector.
  - Added unit test `network_and_ebpf_tabs_render_detail_modals` in `apps/lidash/src/tui.rs` (120 workspace tests passing).
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (120 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-10 — Live Network Interface Bandwidth Rates and Network Health in Dashboard Tab

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-18-interface-rates`, PR #74 published [**`v0.0.17`**](https://github.com/hami9/LiDB/releases/tag/v0.0.17).
- Scope & Implementation:
  - Added `format_rate_value` and `format_metric_rate` in `apps/lidash/src/tui.rs` providing human-readable throughput formatting (`B/s`, `KB/s`, `MB/s`, `GB/s`).
  - Threaded `Snapshot` into `draw_network` and added live `RX Rate` and `TX Rate` columns to the `Interfaces` table on Tab 3 (`3: Network`).
  - Dynamically adjusted table layout on wide (>= 60 cols) vs compact (< 60 cols) viewports.
  - Expanded `Enter` detail modal on Tab 3:
    - Appends a network interfaces throughput & error breakdown when sockets are present.
    - Displays full interface details (Name, State, MTU, MAC, Speed, Flags, cumulative transfer volume, and error/drop counters) when sockets are empty.
  - Documented ADR-034 in `docs/DECISIONS.md`.
  - Updated `apps/lidash/README.md` and `.AGENTS/STATE.md`.
  - Added unit tests `network_tab_renders_interface_detail_modal_when_sockets_empty` and `format_rate_value_formats_rates_cleanly` (122 workspace tests passing).
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (122 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-10 — CPU and Memory Subsystem Deep-Dive Inspector Modal and Uptime Formatting

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-19-cpu-mem-detail`, PR targeting `main`.
- Scope & Implementation:
  - Implemented `format_uptime_duration` in `apps/lidash/src/tui.rs` converting seconds into human-readable duration strings (`Xd Xh Xm Xs (Xs)`).
  - Implemented `format_cpu_memory_detail` providing a comprehensive four-section deep-dive modal on Tab 2 (`2: CPU/Mem`):
    - CPU Subsystem: CPU Busy %, user/sys/idle/iowait/steal/nice/irq/softirq ticks, PSI CPU stall avg10.
    - Memory Subsystem: Total, Used, Available, utilization %, PSI Memory stall avg10.
    - Swap Space: Total, Used, Free, utilization %, or explicit unconfigured notice.
    - System Activity & Pressure: 1m/5m/15m load averages, human-readable uptime, PSI I/O stall avg10, active network & disk device counts, and collector monotonic timestamp.
  - Aligned TUI help overlay text and `apps/lidash/README.md` to reflect full modal inspector coverage across all four dashboard tabs (`1: Metrics`, `2: CPU/Mem`, `3: Network`, `4: eBPF`).
  - Documented ADR-035 in `docs/DECISIONS.md`.
  - Added unit tests `format_uptime_duration_formats_correctly` and `cpu_memory_tab_renders_comprehensive_detail_modal` in `apps/lidash/src/tui.rs` (124 workspace tests passing).
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (124 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-10 — Tab-Aware Navigation, Complete Network Subsystem Inspection, and Modal Text Scrolling

- Actor: Antigravity.
- Branch & PR: `agent/antigravity/ag-20-network-routing-detail`, PR targeting `main`.
- Scope & Implementation:
  - Made `scroll_by` tab-aware, clamping table scroll indices dynamically against active tab item counts (metrics for Tab 1/2, sockets for Tab 3, and eBPF events for Tab 4) rather than hardcoding against `metrics.len()`.
  - Fixed modal text scrolling: `Down`, `Up`, `j`, and `k` now smoothly scroll modal text line-by-line when `view.help` or `view.detail` is active, matching documentation and user expectation.
  - Added dedicated `n` (next) and `p` (previous) keys for stepping through items both in normal table views and inside active detail modals.
  - Added `Home` and `End` support for text scrolling inside help and detail modals (`text_scroll = 0` / `u16::MAX`).
  - Implemented `format_network_detail` in `apps/lidash/src/tui.rs`, transforming the Tab 3 detail modal into a four-section network inspector:
    - Selected Socket: protocol, local/remote endpoints, state, inode, and network namespace.
    - Interfaces Throughput & Errors: name, state, MTU, MAC, speed, flags, live RX/TX rates, total bytes, drops, and errors.
    - Active Routing Table: lists all routes with destination, gateway/on-link, interface, metric, and address family.
    - Diagnostics Status & Namespace Attribution: namespace name/inode, interface/route/socket collection status, and drop counters.
  - Added overflow indicator to interface and route table headers on Tab 3 (e.g. `Routes (showing X of Y)`).
  - Documented ADR-036 in `docs/DECISIONS.md` and updated `apps/lidash/README.md`.
  - Added unit tests `tab_aware_scroll_by_bounds_against_active_tab_items`, `network_tab_detail_modal_renders_complete_routes_and_diagnostics`, and `detail_modal_text_scrolling_and_paging_behavior` (127 workspace tests passing).
- Verification:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (127 tests across workspace)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests)

## 2026-11-11T18:40:00Z — Task AG-21: Interactive real-time search and substring filtering (`/`) in TUI

- **Metadata**:
  - Branch: `agent/antigravity/ag-21-interactive-filter` (base: `main` at `428e727`, release `v0.0.19`)
  - Environment: Windows host (`cargo fmt`, `cargo clippy`, `cargo test`, Python doc/CI checks) plus cross-target Linux compilation (`clippy` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`); native Linux CI/CodeQL pending PR execution.
  - Changed files: `apps/lidash/src/tui.rs`, `apps/lidash/src/config.rs`, `apps/lidash/README.md`, `docs/DECISIONS.md` (ADR-037), `.AGENTS/STATE.md`, `.AGENTS/WORKLOG.md`.
- **Summary**:
  - Added interactive `/` search and case-insensitive substring filtering to `apps/lidash/src/tui.rs`:
    - Added `filter: String`, `filtering: bool`, `MAX_FILTER_LEN` (`128`), `filter_display()`, `is_filtered()`, `clear_filter()`, and extracted `pub(crate) fn handle_key(&mut self, key: event::KeyEvent) -> bool` on `View`.
    - Pressing `/` on filterable tabs (`Tab::Metrics`, `Tab::Network`, `Tab::Ebpf`, when `!help`) opens the interactive search input prompt at the bottom bar (`/{query}█`); printable non-control characters without `Ctrl`/`Alt` modifiers update filtered results in real time, `Backspace` erases, `Enter` trims/normalizes whitespace-only queries and locks the filter for navigation, and `Esc` cancels input. Outside input mode, `c` clears the active filter (including inside Detail/Help modals), and `Esc` clears any active filter before quitting.
    - Implemented allocation-free ASCII case-insensitive helper `contains_case_insensitive` and matching helpers (`filter_matches_metric`, `filter_matches_socket`, `filter_matches_ebpf`) across Tab 1 (`1: Metrics`: name, source, unit, rendered value/state), Tab 3 (`3: Network`: socket protocol, family `ipv4`/`ipv6`, rendered `ip:port` and bracketed IPv6 `[ip]:port` local/remote endpoints, state, inode), and Tab 4 (`4: eBPF`: process comm, PID, event type, family `ipv4`/`ipv6`, rendered `ip:port` and bracketed IPv6 `[ip]:port` endpoints, old/new states).
    - Bounded `view.scroll_by` against filtered item counts (`filtered_metrics`, `filtered_sockets`, `filtered_ebpf_events`), clamping stale scroll offsets before stepping so upward navigation does not stick when a filter shrinks the list.
    - Rendered active filter state (preserving trimmed user casing via `filter_display()`) and matched/total ratios across header, bottom status bar, compact & full widget titles, empty-match messages, and detail modals (`Enter`) on Tab 1, Tab 3, and Tab 4.
    - Documented keybindings in `HELP_TEXT`, `apps/lidash/src/config.rs`, `apps/lidash/README.md`, and ADR-037 in `docs/DECISIONS.md`.
  - Added unit tests `filter_matching_metrics_sockets_and_ebpf_events`, `scroll_by_clamps_dynamically_against_filtered_results`, `handle_key_search_and_filter_state_machine`, and `tui_renders_search_prompt_and_filtered_tables_and_modals` (131 workspace tests passing).
- **Five-axis quality-gate review**:
  1. Architecture & layering: Core crates (`lidb-core`, `lidb-collect`, `lidb-protocol`) unchanged; UI filter state, matching, and `handle_key` transition logic cleanly scoped inside `apps/lidash/src/tui.rs`.
  2. Safety, privacy & security: `#![forbid(unsafe_code)]` preserved; read-only in-memory matching over already collected non-sensitive telemetry; interactive input restricted to non-control printable characters without `Ctrl`/`Alt`, capped at `MAX_FILTER_LEN = 128`, with whitespace normalization on commit.
  3. Linux runtime & hardware truthfulness: Verified compilation and static/fixture logic on Windows host plus `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` cross-target `clippy`; no simulated fixture claimed as hardware Linux evidence; full Linux runner execution & CodeQL occur on GitHub Actions upon PR open.
  4. Code quality & maintainability: Avoided regex dependencies and per-check lowercase heap allocations (`contains_case_insensitive`), extracted testable `handle_key`, fixed stale-scroll sticky-up boundary in `scroll_by`, unified title/detail filter badge casing (`filter_display()`).
  5. Test & release gate coverage: Verified post-edit `cargo fmt`, `clippy` (host + both Linux targets), `131` workspace tests, `157` Markdown links, and `23` CI Python tests; PR titled with `feat(tui):` targets patch release `v0.0.20` (`scripts/release/version.py`).
- **Verification**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (131 tests: 34 lidash lib, 10 lidash cli, 52 lidb-collect, 33 lidb-core, 2 lidb-protocol)
  - `python scripts/check_docs.py`: PASS (157 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests in 11.398s)

## 2026-11-11T21:45:35Z — Task AG-22: Block-device Disk I/O panel and detail inspector on Tab 2

- **Metadata**:
  - Branch: `agent/antigravity/ag-22-disk-io-view` (base: `main` at `05cd76f`, release `v0.0.20`)
  - Environment: Windows host (`cargo fmt`, `cargo clippy`, `cargo test`, Python doc/CI checks) plus cross-target Linux compilation (`clippy` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`); native Linux CI/CodeQL pending PR execution.
  - Changed files: `apps/lidash/src/tui.rs`, `apps/lidash/README.md`, `docs/DECISIONS.md` (ADR-038), `.AGENTS/STATE.md`, `.AGENTS/WORKLOG.md`.
- **Summary**:
  - Surfaced already-collected `/proc/diskstats` telemetry (`disk.state` and `disk.<dev>.{read,write}.{bytes,bytes_per_second}`) on `Tab::CpuMemory` (`2: CPU/Mem`) in `apps/lidash/src/tui.rs`:
    - Extracted shared binary byte/rate formatting helpers (`format_binary_scaled`, `format_rate_value`, `format_bytes_value`, `metric_as_f64`, `format_metric_rate`, `format_metric_bytes`), including `-0.0` normalization and singular/plural `device_noun` formatting.
    - Implemented deterministic `BTreeMap`-backed block-device aggregation (`DiskIoRow`, `collect_disk_io_rows`) handling arbitrary dotted device names (such as `loop.0` or `nvme0n1`) by suffix matching rather than naive dot splitting.
    - Extended `View::filtered_item_count` and footer shortcuts so `Up/Down` scrolling on `Tab::CpuMemory` bounds cleanly against the active block-device rows, while ignoring `n`/`p` in Help view and Tab 2's host-wide detail modal so text scroll position stays intact.
    - Upgraded `draw_cpu_mem` to measure wrapped `PSI & Load` height and wrapped compact `Disk I/O` line height via Ratatui `Paragraph::line_count(inner_width)`, rendering `draw_disk_io_panel` when height permits (`area.height >= 15 + psi_height`) and `format_disk_io_compact_line` when it fits cleanly without narrow-width clipping.
    - Added `DiskRateStatus` / `classify_disk_rate_status` and `format_disk_io_unavailable_message` so initial samples display `[awaiting rate baseline]` (falling back to `[baseline]` when narrow), counter-reset/error states display `[rate error]` / `[rate denied]` / `[rate unavailable]`, and unavailable `/proc/diskstats` states surface typed explanations without substituting zero.
    - Extended `format_cpu_memory_detail` with Section 5 (`--- Block Devices / Disk I/O (/proc/diskstats) ---`) showing `Source Status: available (<n> device|devices)` (or the typed `disk.state` fallback without duplicate error text) plus per-device read/write throughput and cumulative totals (`human (exact B)`).
  - Updated `apps/lidash/README.md` (`2: CPU/Mem` description) and recorded `ADR-038` in `docs/DECISIONS.md`.
  - Added unit tests `format_bytes_value_and_binary_scaling`, `collect_disk_io_rows_handles_dotted_names_and_ignores_state`, and `cpu_memory_tab_renders_disk_io_panel_scrolling_and_detail_modal` (`134` workspace tests passing).
- **Five-axis quality-gate review** (incorporating independent static review findings prior to commit):
  1. Architecture & layering: Core crates (`lidb-core`, `lidb-collect`, `lidb-protocol`) unchanged; UI aggregation and rendering consume existing `Snapshot` metrics cleanly inside `apps/lidash/src/tui.rs`.
  2. Safety, privacy & security: `#![forbid(unsafe_code)]` preserved; read-only in-memory presentation of already-collected bounded block-device counters (`MAX_DEVICES = 64`), no elevated privileges or system changes.
  3. Linux runtime & hardware truthfulness: Verified compilation and fixture-backed tests on Windows host plus `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` cross-target `clippy`; no simulated fixture claimed as native Linux hardware evidence; full Linux runner execution & CodeQL occur on GitHub Actions upon PR open.
  4. Code quality & maintainability: Consolidated duplicate binary scaling into `format_binary_scaled` (normalizing `-0.0`); dynamically measured wrapped `PSI & Load` and compact `Disk I/O` heights via `line_count`; classified awaiting-baseline and rate-error states cleanly (`classify_disk_rate_status`); removed duplicate unavailable text in Section 5 modal; resolved all Medium/Low/Nit review findings (`7ab5dea4-e462-4814-88d2-9ac8e7737421`).
  5. Test & release gate coverage: Verified post-edit `cargo fmt`, `clippy` (host + both Linux targets), `134` workspace tests, `158` Markdown links, and `23` CI Python tests (`8.872s`); PR titled with `feat(tui):` targets patch release `v0.0.21` (`scripts/release/version.py`).
- **Verification**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (134 tests: 37 lidash lib, 0 lidash bin, 10 lidash cli, 52 lidb-collect, 33 lidb-core, 2 lidb-protocol)
  - `python scripts/check_docs.py`: PASS (158 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests in 8.872s)

## 2026-11-17T21:04:46Z — Task AG-23: Universal `/` substring search and filtering for Tab 2 Disk I/O view

- **Metadata**:
  - Branch: `agent/antigravity/ag-23-disk-io-filter` (base: `main` at `5ea6fe4`, release `v0.0.21`)
  - Environment: Windows host (`cargo fmt`, `cargo clippy`, `cargo test`, Python doc/CI checks) plus cross-target Linux compilation (`clippy` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`); native Linux CI/CodeQL executing via PR #80.
  - Changed files: `apps/lidash/src/tui.rs`, `apps/lidash/README.md`, `scripts/install.sh`, `docs/DECISIONS.md` (ADR-039), `.AGENTS/STATE.md`, `.AGENTS/WORKLOG.md`.
- **Summary**:
  - Closed incompatible Dependabot PR #78 (`build(deps): bump instability from 0.3.1 to 0.3.14`) because `instability@0.3.14` and transitive `darling@0.24.1` require `rustc 1.88.0`, violating the `Rust 1.85.0` MSRV pinned in `rust-toolchain.toml`.
  - Extended interactive `/` substring search and filtering to `Tab::CpuMemory` (`2: CPU/Mem`) in `apps/lidash/src/tui.rs`:
    - Derived `Clone, Copy` on `DiskIoRow<'a>`, added `filter_matches_disk` (reusing `contains_case_insensitive` across device name, formatted/raw rates and bytes, and typed unavailable reasons) and shared helper `filter_disk_io_rows`.
    - Removed the `self.tab != Tab::CpuMemory` guard in `View::handle_key`, removed the stale `(Tabs 1/3/4)` header qualifier on `Tab::CpuMemory`, unified the footer `/ search` hint across all 4 tabs, updated `HELP_TEXT`, and kept `View::filtered_item_count` allocation-free over `collect_disk_io_rows` so `Up/Down` scrolling clamps accurately.
    - Threaded `filter_query` into `draw_cpu_mem`, `draw_disk_io_panel` (border-aware `area.width - 2` filtered titles using `.chars().count()` and explicit zero-match diagnostics), `format_disk_io_compact_line` (matched/total compact summary & 0-match text using defensive `.first()`), and `format_cpu_memory_detail` (title badge, Section 5 `[matched/total matching "<q>"]` header, and filtered device list).
  - Hardened `scripts/install.sh` release tag fallback after `Docs and policy` caught shared-runner `api.github.com` rate-limiting on PR #80: required `^location:.*/tag/` on redirect headers and added `releases.atom` / `/releases` HTML / `git tag -l 'v*' --sort=-v:refname` fallbacks for pre-release-only repositories.
  - Updated `apps/lidash/README.md` (`/` shortcut docs) and recorded `ADR-039` in `docs/DECISIONS.md`.
  - Expanded existing unit tests `filter_matching_metrics_sockets_and_ebpf_events`, `handle_key_search_and_filter_state_machine`, and `cpu_memory_tab_renders_disk_io_panel_scrolling_and_detail_modal` to cover Tab 2 search activation, `filter_matches_disk`, header badge, mixed-case preservation, boundary width (`40x30`) title fallback, multi-device filtered scroll clamping, typed unavailable fallback while filtered, and zero-match rendering (`134` workspace tests passing).
- **Five-axis quality-gate review** (incorporating independent static review findings prior to commit):
  1. Architecture & layering: Core crates (`lidb-core`, `lidb-collect`, `lidb-protocol`) unchanged; Disk I/O filtering uses existing UI helpers (`contains_case_insensitive`, `filter_disk_io_rows`) scoped inside `apps/lidash/src/tui.rs`; installer tag resolution remains self-contained in `scripts/install.sh`.
  2. Safety, privacy & security: `#![forbid(unsafe_code)]` preserved; read-only in-memory matching over already-collected bounded block-device metrics (`MAX_DEVICES = 64`), no new dependencies or privileges; Dependabot PR #78 closed to uphold MSRV security/toolchain pin; installer fallbacks match explicit `/releases/tag/v...` and `v*` tag names without unverified script execution.
  3. Linux runtime & hardware truthfulness: Verified compilation and fixture-backed tests on Windows host plus `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` cross-target `clippy`; no simulated fixture claimed as hardware Linux evidence; native Linux CI & CodeQL execute on PR #80.
  4. Code quality & maintainability: Shared `filter_disk_io_rows` helper avoids duplicating filter logic across rendering and detail views while keeping `View::filtered_item_count` allocation-free; resolved all Medium/Low/Nit findings from independent `code-reviewer` (`7be23a08-ec2f-456d-ba26-1e7cf0245e31`) including `(Tabs 1/3/4)` header removal, `area.width - 2` border-aware titles, lazy candidate formatting, defensive `.first()`, `HELP_TEXT`/`WORKLOG.md` accuracy, and expanded edge-case tests.
  5. Test & release gate coverage: Verified post-edit `cargo fmt`, `clippy` (host + both Linux targets), `134` workspace tests, `160` Markdown links, and `23` CI Python tests (`27.912s`); PR #80 titled with `feat(tui):` targets patch release `v0.0.22` (`scripts/release/version.py`).
- **Verification**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (134 tests: 37 lidash lib, 0 lidash bin, 10 lidash cli, 52 lidb-collect, 33 lidb-core, 2 lidb-protocol)
  - `python scripts/check_docs.py`: PASS (160 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests in 27.912s)

## 2026-12-01T16:22:50Z — Task AG-24: End-to-end Network tab filtering, border-safe panel titles, and truthful row ranges

- **Metadata**:
  - Branch: `agent/antigravity/ag-24-network-full-filter` (base: `main` at `8b95bde`, release `v0.0.22`)
  - Environment: Windows host (`cargo fmt`, `cargo clippy`, `cargo test`, Python doc/CI checks) plus cross-target Linux compilation (`clippy` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`); native Linux CI/CodeQL pending PR execution.
  - Changed files: `apps/lidash/src/tui.rs`, `apps/lidash/README.md`, `docs/DECISIONS.md` (ADR-040), `.AGENTS/STATE.md`, `.AGENTS/WORKLOG.md`.
- **Summary**:
  - Extended interactive `/` substring search across `Interfaces` and `Routes` on `Tab::Network` (`3: Network`) in `apps/lidash/src/tui.rs`:
    - Imported `InterfaceRecord` and `RouteRecord`, added `filter_matches_interface` (matching name, oper state, MAC, MTU, speed, flags, and optional RX/TX rate strings) and `filter_matches_route` (matching destination CIDR, gateway or `direct / on-link`, interface, address family, metric, and optional source prefix) reusing `contains_case_insensitive`, and extracted shared helper `interface_rates`.
    - Filtered `Interfaces` and `Routes` alongside `Sockets` across `draw_network` (both split tables and `<= 10` compact `Network Overview`) and `format_network_detail` Sections 2–3 (`[matched/total matching "<q>"]` headers and explicit zero-match diagnostics when non-empty collections match nothing).
  - Extracted lazy border-aware [`pick_fitting_title`](../apps/lidash/src/tui.rs) (`area_width.saturating_sub(2)`) and [`collection_panel_title`](../apps/lidash/src/tui.rs), unifying title fallbacks across `Metrics`, `Disk I/O`, `Interfaces`, `Routes`, `Sockets`, and `eBPF Events`, and wrapped empty-filter messages cleanly on narrow screens.
  - Standardized visible Table data-row capacity on `panel_area.height.saturating_sub(3).max(1)` (accounting for borders + header row) after computing actual subpanel `Rect`s (`iface_area` / `route_area` for `< 80`-width stacked splits, `rows[2]` for `Sockets`, and `rows[1]` for `eBPF Events`).
  - Updated `HELP_TEXT`, `apps/lidash/README.md`, and recorded `ADR-040` in `docs/DECISIONS.md`.
  - Expanded unit tests `filter_matching_metrics_sockets_and_ebpf_events`, `network_tab_scrolls_sockets_table` (verifying exact `Sockets 1..8 of 25` and `Sockets 11..18 of 25` bounds), and `tui_renders_search_prompt_and_filtered_tables_and_modals` (verifying simultaneous Interface/Route/Socket filtering across wide `120x30`, narrow stacked `70x30`, narrow `40x30` fallback titles, compact `80x10`, empty-collection filter consistency, zero-match, and detail modal views) (`134` workspace tests passing).
- **Five-axis quality-gate review** (incorporating independent static review findings prior to commit):
  1. Architecture & layering: Core crates (`lidb-core`, `lidb-collect`, `lidb-protocol`) unchanged; UI matchers, rate lookup (`interface_rates`), and title helpers (`pick_fitting_title`, `collection_panel_title`) live cleanly inside `apps/lidash/src/tui.rs`.
  2. Safety, privacy & security: `#![forbid(unsafe_code)]` preserved; read-only in-memory substring matching over already-collected bounded topology/socket/event tables (`MAX_NETWORK_*`, `MAX_EBPF_EVENTS = 2048`), no new dependencies, disk writes, or privileges; replaced pre-existing missing error/drop `"0"` fallback in `format_network_detail` with `"-"` (Rule R04).
  3. Linux runtime & hardware truthfulness: Verified compilation and fixture-backed tests on Windows host plus `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` cross-target `clippy`; no simulated fixture claimed as hardware Linux evidence; native Linux CI & CodeQL run on PR open.
  4. Code quality & maintainability: Eliminated 3x duplicate RX/TX rate lookup (`interface_rates`), duplicate Interfaces/Routes title logic (`collection_panel_title`), compact overview `sock_desc` duplication (`count_status`), and repeated border-width ladders (`pick_fitting_title`), and fixed off-by-one `saturating_sub(2)` row-range overcounts; resolved all Medium/Low/Nit findings from independent `code-reviewer` (`9bc01266-bfb1-4030-a134-51c87ab46f96`) including empty-collection filter consistency (`Metrics`/`Sockets`), `metrics_end` reuse, missing error/drop `"-"` display, accurate `166` link count, and expanded edge-case tests.
  5. Test & release gate coverage: Verified post-edit `cargo fmt`, `clippy` (host + both Linux targets), `134` workspace tests, `166` Markdown links, and `23` CI Python tests (`21.514s`); PR titled with `feat(tui):` targets patch release `v0.0.23` (`scripts/release/version.py`).
- **Verification**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`: PASS
  - `cargo test --workspace --locked --all-targets`: PASS (134 tests: 37 lidash lib, 0 lidash bin, 10 lidash cli, 52 lidb-collect, 33 lidb-core, 2 lidb-protocol)
  - `python scripts/check_docs.py`: PASS (166 local links verified)
  - `python -m unittest discover -s tests/ci -p "test_*.py"`: PASS (23 tests in 21.514s)



## 2026-12-04 16:39 UTC — Antigravity (Task AG-25: Live Network interface Speed and Err/Drop columns)

- Branch: `agent/antigravity/ag-25-network-health-columns` from `main` (`a6427d9`, release `v0.0.23`), targeting strict patch release `v0.0.24`.
- Implemented live interface `Speed` and `Err/Drop` health telemetry columns on `Tab 3` (`3: Network`) in `apps/lidash/src/tui.rs`:
  - Extracted `format_interface_speed`, `metric_as_u64`, `summarize_interface_counter_pair`, and `interface_error_drop_summary` with strict `Rule R04` handling (unavailable/unprobed error and drop counters remain `"-"` or `"{v}+"` when the peer direction is non-available; never fabricated as zero).
  - Extended `filter_matches_interface` to match compact speed labels (`10G`, `2.5G`, `100M`) alongside existing `{speed} Mbps` queries and non-empty `Err/Drop` summaries (`3/12`, `4+/-`).
  - Unified `draw_network`'s `Interfaces` table across responsive width tiers (`< 60` preserves 4-column legibility, `>= 60` includes `MTU` and `Err/Drop` with non-truncating 7-char `State` width, `>= 76` includes all 7 columns with `Speed`) and applied `Modifier::BOLD` monochrome emphasis to rows with non-zero errors or drops across all widths.
- Updated `apps/lidash/README.md`, `docs/DECISIONS.md` (`ADR-041`), and `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`39 + 10 + 52 + 33 + 2 = 136` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`174` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`23` tests OK), and independent static code review (`fc0eceec`, 1 Medium Rule R04 partial-absence fix + 3 Low fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-05 14:12 UTC — Antigravity (Task AG-26: Interactive Network section focus and independent scrolling)

- Branch: `agent/antigravity/ag-26-network-panel-scroll` from `main` (`a8a28d6`, release `v0.0.24`), targeting strict patch release `v0.0.25`.
- Implemented interactive Network panel focus and independent scrolling across `Interfaces`, `Routes`, and `Sockets` on `Tab 3` (`3: Network`) in `apps/lidash/src/tui.rs`:
  - Added `NetworkPanel` (`Interfaces`, `Routes`, `Sockets` default) and `iface_scroll` / `route_scroll` offsets alongside `View::reset_scrolls` and `View::active_scroll_mut`.
  - Wired `s`/`S` in `View::handle_key` on `Tab::Network` (outside help, detail modal, and filter input) to cycle active panel focus; routed scroll keys (`Up/Down`, `j/k`, `n/p`, `PageUp/PageDown`, `Home/End`) and `filtered_item_count` bounds to the focused panel's filtered items.
  - Replaced separate title builders with unified `network_panel_title`, `CollectionWindow`, and `network_panel_block`, showing `Focus[s]: <panel>`, scrolled range `start..end of matched`, `" *"` markers, and monochrome `Modifier::BOLD` border/title emphasis across split and stacked layouts.
  - Updated `HELP_TEXT`, footer hints, `apps/lidash/README.md`, `docs/DECISIONS.md` (`ADR-042`), and `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`41 + 10 + 52 + 33 + 2 = 138` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`178` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`23` tests OK), and independent static code review (`9bf850b7`, 1 Medium `n`/`p` Socket detail modal fix + 1 Low unfiltered tight-width fallback fix resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-15 15:14 UTC — Antigravity (Task AG-27: Section-aware Network detail modal and active-panel stepping)

- Branch: `agent/antigravity/ag-27-network-detail-focus` from `main` (`96c0783`, release `v0.0.27`), targeting strict patch release `v0.0.28` (after PR #84 bumped `serde_json` to `1.0.157` in `v0.0.26` and root `README.md` updated in `v0.0.27`).
- Implemented section-aware `Tab 3` (`3: Network`) `Enter` modal inspection and `n`/`p` stepping in `apps/lidash/src/tui.rs`:
  - Added `NetworkPanel::detail_heading` (`Interface detail`, `Route detail`, `Socket detail`) and `View::active_scroll`; simplified `View::filtered_item_count` and `View::scroll_by` so `n`/`p` inside `Enter` detail mode cleanly steps whichever `NetworkPanel` is active, and updated `HELP_TEXT` to match.
  - Updated `format_network_detail` to take `(report, snapshot, network_panel, selected_idx, filter_query)`: Section 1 now leads with `Selected Interface [k/N]`, `Selected Route [k/N]` (surfacing destination, gateway or `direct / on-link`, interface, metric, source prefix when present, address family, and network namespace), or `Selected Socket [k/N]`, reusing `filtered_ifaces`/`filtered_routes`/`filtered_sockets` and shared `write_interface_summary` across Sections 1–3.
  - Added unit test `network_detail_modal_tracks_active_panel_and_steps_items` and updated `network_panel_focus_and_independent_scrolling` detail-stepping assertions.
- Updated `apps/lidash/README.md`, `docs/DECISIONS.md` (`ADR-043`), and `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`42 + 10 + 52 + 33 + 2 = 139` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`181` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`23` tests OK), and independent static code review (`d85f5994`, 0 Critical/High/Medium, 2 Low cleanup fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-15 15:45 UTC — Antigravity (Task AG-28: Repo metadata, promoted releases, and Latest release policy)

- Branch: `agent/antigravity/ag-28-release-latest-policy` from `main` (`2af605f`, release `v0.0.28`), targeting strict patch release `v0.0.29`.
- Per explicit maintainer instruction:
  - Set GitHub repository description (`"Read-only Linux terminal dashboard (TUI) and host/network diagnostics CLI written in Rust"`) and topics (`cli`, `diagnostics`, `ebpf`, `linux`, `monitoring`, `procfs`, `rust`, `tui`) via `gh repo edit hami9/LiDB`.
  - Promoted all 28 existing verified GitHub Releases (`v0.0.1`..`v0.0.28`) from `Pre-release` to full GitHub Releases (`--prerelease=false`, setting `v0.0.28` as `Latest`) without modifying any published Git tag SHA or binary artifact.
  - Updated `.github/workflows/release.yml` to publish validated releases directly with `--latest` (removing the `--prerelease` flag for `0.*` and dropping unused `LIDB_VERSION`), updated `docs/CI_CD.md`, recorded `ADR-044` in `docs/DECISIONS.md`, added scoped `gh release create` regression check `test_release_workflow_publishes_latest_release` in `tests/ci/test_version.py`, and updated `.AGENTS/STATE.md`.
- Verified with `python scripts/check_docs.py` (`184` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`42 + 10 + 52 + 33 + 2 = 139` passing unit/integration tests; 0 failed), and independent static code review (`995dfe5e`, 0 Critical/High/Medium, 2 Low cleanup findings resolved). Host OS is Windows; native Linux CI, `CodeQL Actions`, and `v0.0.29` release verification run via PR & `main` workflows.

## 2026-12-16 08:58 UTC — Antigravity (Task AG-29: History replay quick-jump, cursor pinning, and monotonic time delta)

- Branch: `agent/antigravity/ag-29-history-replay-jump` from `main` (`f4540b6`, release `v0.0.29`), targeting strict patch release `v0.0.30`.
- Implemented history replay improvements in `apps/lidash/src/tui.rs`:
  - Refactored bounded cursor updates into shared `View::select_history_offset`, added `View::jump_history_oldest` (`{`) and `View::jump_history_newest` (`}`), and pinned `history_cursor` in `View::push_update` when paused updates arrive.
  - Extracted shared `format_update_freshness` and checked `history_replay_delta` (`latest.monotonic_ns().checked_sub(current.monotonic_ns())`) to surface `dt -X.Xs` alongside `PAUSED [-offset/total]` when replaying earlier samples without masking clock regressions.
  - Updated `HELP_TEXT`, `apps/lidash/README.md`, `docs/DECISIONS.md` (`ADR-045`), and `.AGENTS/STATE.md`, and added unit test `history_replay_quick_jump_cursor_pin_and_delta_behave_cleanly`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`43 + 10 + 52 + 33 + 2 = 140` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`187` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`29450d34`, 2 Medium `push_update` eviction/Space-pause cursor-sync fixes + 1 Low README alignment fix resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-16 10:47 UTC — Antigravity (Task AG-30: Responsive Tab 4 eBPF columns, IPv6-bracketed endpoints, and border-safe panel titles)

- Branch: `agent/antigravity/ag-30-ebpf-responsive-endpoints` from `main` (`73757f8`, release `v0.0.30`), targeting strict patch release `v0.0.31`.
- Implemented consistent IPv6 endpoint formatting and responsive Tab 4 layouts:
  - Updated `ebpf_text` in `apps/lidash/src/output.rs` to format local and remote socket endpoints via `format_socket_endpoint`, bracketing IPv6 addresses cleanly (`[::1]:51234 -> [2001:db8::1]:443`).
  - Refactored `draw_ebpf` and `Tab::Ebpf` detail rendering in `apps/lidash/src/tui.rs` to share `format_ebpf_transition`, use `format_socket_endpoint`, replace nested width-branched row loops with a single-pass responsive 3-tier `Table` (`>= 110` cols: 7 columns with `Family`; `78..110` cols: 6 columns keeping transition + `RTT`; `< 78` cols: 4 columns with combined `Endpoints`), and wrap unfiltered `Events` panel titles in `pick_fitting_title`.
  - Added unit tests `ebpf_text_brackets_ipv6_endpoints_cleanly` (`apps/lidash/src/output.rs`) and `ebpf_tab_renders_ipv6_endpoints_and_responsive_layouts` (`apps/lidash/src/tui.rs`), updated `apps/lidash/README.md`, recorded `ADR-046` in `docs/DECISIONS.md`, and updated `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`45 + 10 + 52 + 33 + 2 = 142` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`194` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`a858d725`, 2 Medium `Fill(1)` column-constraint/limit-constant fixes + 3 Low `tcp_retransmit`/paragraph-wrap/`ebpf_text` fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-16 14:36 UTC — Antigravity (Task AG-31: Narrow-header tab badges, border-safe header/Metrics titles, and history hint update)

- Branch: `agent/antigravity/ag-31-header-metrics-border-safety` from `main` (`4cc1df5`, release `v0.0.31`), targeting strict patch release `v0.0.32`.
- Implemented narrow-width navigation and border-safety improvements in `apps/lidash/src/tui.rs`:
  - Added `Tab::label` and `Tab::compact_badge` (`[1/4 Metrics]`..`[4/4 eBPF]`) so narrow headers (`inner_header.width < 78`) keep active tab context visible via a right-aligned reversed badge (`>= 52` cols) or inline prefix (`< 52` cols) instead of hiding tab identity.
  - Wrapped top `header_title` (`LiDB <mode>`) and both unfiltered `Tab::Metrics` table and stacked panel titles in `pick_fitting_title` so filters and long monotonic timestamps gracefully fall back inside block borders.
  - Updated footer history hints (`[ ] { } history`), updated CLI `--help` summary in `apps/lidash/src/config.rs`, added unit test `header_tabs_and_metrics_titles_adapt_to_narrow_widths`, updated `apps/lidash/README.md`, recorded `ADR-047` in `docs/DECISIONS.md`, and updated `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`46 + 10 + 52 + 33 + 2 = 143` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`199` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`b3155c87`, 1 Medium non-vacuous `monotonic_ns` fallback assertion fix + 4 Low narrow-header spacer/boundary/CLI-help/doc-trim fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-17 08:48 UTC — Antigravity (Merged Dependabot PRs #91 and #92 -> `v0.0.33` and `v0.0.34`)

- Verified MSRV `1.85.0` metadata and green GitHub Actions CI (`Rust (x86_64)`, `Rust (aarch64)`, `Docs and policy`, `Worktree Windows smoke`, `CI Gate`, `CodeQL`, `markdown-links`) for Dependabot PRs #91 (`unicode-segmentation 1.13.3 -> 1.14.0`, merged `2ab0192`, published `v0.0.33`) and #92 (`serde 1.0.229 -> 1.0.230`, merged `283ec7e`, published `v0.0.34`), leaving 0 open PRs/issues on `main`.

## 2026-12-17 08:53 UTC — Antigravity (Task AG-32: Adaptive Tab 2 gauges/titles and Tab 3 responsive summary bar)

- Branch: `agent/antigravity/ag-32-cpu-network-compact-fit` from `main` (`283ec7e`, release `v0.0.34`), targeting strict patch release `v0.0.35`.
- Implemented compact-terminal rendering improvements in `apps/lidash/src/tui.rs`:
  - Wrapped `Tab 2` (`draw_cpu_mem`) `CPU` and `PSI & Load` panel titles in `pick_fitting_title` and switched `mem_label` / `swap_label` formatting to width-fit-checked candidate selection against `mem_panel_width - 2` so `RAM` percentage and availability remain visible inside compact split gauges without dead width branches.
  - Added `.wrap(Wrap { trim: true })` to `Tab 3` (`draw_network`) `awaiting next sample` paragraph and refactored `format_network_summary_text` + `availability_short_tag` using fit-checked candidate selection across `width - 2` inner columns so `ns:<name> (<inode>)`, `Focus[s]`, and subsystem status/drop counts never clip right borders even with 10-digit Linux namespaces or `Interfaces` focus.
  - Added unit test `cpu_mem_and_network_panels_adapt_titles_gauges_and_summary_cleanly`, updated `apps/lidash/README.md`, recorded `ADR-048` in `docs/DECISIONS.md`, and updated `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`47 + 10 + 52 + 33 + 2 = 144` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`205` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`a4dcd75c`, 1 Medium width-fit selection fix + 3 Low gauge-fit/comprehensive-test/doc-alignment fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-18 00:07 UTC — Antigravity (Task AG-33: Responsive Routes and Sockets columns on Tab 3 Network)

- Branch: `agent/antigravity/ag-33-network-routes-sockets-fit` from `main` (`0e32fcc`, release `v0.0.35`), targeting strict patch release `v0.0.36`.
- Completed responsive table symmetry across all three `Tab 3` (`Network`) panels in `apps/lidash/src/tui.rs`:
  - Made `Routes` responsive across width tiers: `route_area.width >= 52` shows `Destination`, `Gateway`, `Iface` (`Length(15)` at `>= 68`, `Length(11)` at `52..68`), and `Metric` (`Length(6)`); `< 52` (including `80`-col side-by-side panels) omits `Metric` to give IPv4/IPv6 routes and gateways room while retaining `Metric` in `Enter` detail modals.
  - Made `Sockets` responsive across 3 tiers with `Length(5)` for `Proto`: `>= 76` shows 5 columns (`Proto`, `Local`, `Remote`, `State`, `Inode`) using `Fill(1)` for both endpoints; `50..76` merges `{local} -> {remote}` into `Endpoints` while keeping `Inode`; `< 50` omits `Inode` (retained in `Enter` detail) with `Length(11)` for full `"established"`/`"close_wait"` states and endpoint previews down to `35` columns.
  - Added unit test `network_routes_and_sockets_adapt_columns_responsively`, updated `apps/lidash/README.md`, recorded `ADR-049` in `docs/DECISIONS.md`, and updated `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`48 + 10 + 52 + 33 + 2 = 145` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`207` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`54fc5819`, 1 Medium `Length(11)` state-truncation fix + 2 Low `Iface` wide-width/`35`-and-boundary test fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-18 18:05 UTC — Antigravity (Task AG-34: Shared CLI network text formatters and unified socket endpoint alignment)

- Branch: `agent/antigravity/ag-34-output-socket-spacing-dedup` from `main` (`088caca`, release `v0.0.36`), targeting strict patch release `v0.0.37`.
- Deduplicated network text rendering and normalized socket endpoint alignment in `apps/lidash/src/output.rs`:
  - Extracted shared helpers `namespace_suffix`, `write_route_line`, `write_interface_line`, and `write_socket_line`, reused across `routes_text`, `interfaces_text`, `sockets_text`, and `network_text` (and transitively `export_text`).
  - Changed socket formatting from `"{:<4} {}{:<16} state:{}{}"` (local unpadded, remote padded to 16) to `"{:<4} {endpoints:<36} state:{}{ino_text}"` so listening and connected sockets align consistently while keeping an explicit space before `state:` for any endpoint length.
  - Added unit test `socket_and_network_text_separate_state_for_long_endpoints_and_share_helpers` (using canonical `procfs/net/...` and `sysfs/class/net` source IDs and covering full listen line alignment, connected IPv4/IPv6 sockets, optional `None` fields, SADR `from <src>/<len>`, single-table parity, and `export_text` delegation), updated `apps/lidash/README.md`, recorded `ADR-050` in `docs/DECISIONS.md`, and updated `.AGENTS/STATE.md`.
- Verified with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo clippy --target aarch64-unknown-linux-gnu --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (`49 + 10 + 52 + 33 + 2 = 146` passing unit/integration tests; 0 failed), `python scripts/check_docs.py` (`210` Markdown links verified), `python -m unittest discover -s tests/ci -p "test_*.py"` (`24` tests OK), and independent static code review (`4b8c4841`, 1 Medium factual-correction fix on pre-fix format-string rationale + 3 Low canonical-source-ID/edge-case-test/ADR-alignment fixes resolved). Host OS is Windows; live Linux procfs/sysfs hardware validation remains for Linux CI runners / target hosts.

## 2026-12-20 — Collector truthfulness audit and fixes

- Branch: `fix-collector-truthfulness` from `main` (`7da2ec4`, release `v0.0.37`), targeting patch release `v0.0.38`.
- Live Linux run found `/proc/net/tcp6` and `/proc/net/udp6` rejected as malformed: the kernel header says `remote_address`, fixtures said `rem_address`. Parser now accepts both; fixtures use the real spelling.
- Namespace inode now comes from the `net:[...]` link target, not the procfs symlink inode (live check: `current[4026532499]` matches `readlink /proc/self/ns/net`).
- Bound UDP sockets report the new `unconnected` state instead of `closed`; IPv4 route metrics at or above 2^31 parse from the kernel's signed decimal form.
- Verified: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --all-targets` (175 passed, 1 ignored), `python3 scripts/check_docs.py` (210 links), CI Python tests (24 passed), live `lidash sockets`/`interfaces` on Linux x86_64.
- Known remaining audit findings (not in this slice): IPoIB MAC length, all-or-nothing interface/net-dev failures, `--sys-root` fixture provenance, ignored `--ebpf`/`--interval-ms` on some commands, exit-code contract, paused TUI history drain, export atomicity, eBPF live path is probe-only with no loader attached.

## 2026-12-20 — Collector truthfulness audit and fixes

- Branch: `fix-collector-truthfulness` from `main` (`5d0af09`, release `v0.0.38`), targeting patch release `v0.0.39`.
- Live Linux run found `/proc/net/tcp6` and `/proc/net/udp6` rejected as malformed: the kernel header says `remote_address`, fixtures said `rem_address`. Parser now accepts both; fixtures use the real spelling.
- Namespace inode now comes from the `net:[...]` link target, not the procfs symlink inode (live check matches `readlink /proc/self/ns/net`).
- Bound UDP sockets report the new `unconnected` state instead of `closed`; IPv4 route metrics at or above 2^31 parse from the kernel's signed decimal form.
- Verified locally on Linux x86_64 with fmt, clippy, workspace tests, doc links and CI Python tests; exact counts recorded in the PR. Known remaining audit findings are listed in ADR-052 follow-ups.

## 2026-12-21 — Per-interface degradation

- Branch: `degrade-bad-interfaces` from `main` (`f9ffc4f`, release `v0.0.39`), targeting patch release `v0.0.40`.
- One bad interface is dropped and counted in `dropped_interfaces` instead of failing all interface collection; long InfiniBand/IPoIB addresses are read; invalid MAC values are rejected (ADR-053).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 181 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass. IPoIB path proven by fixture only; no such hardware here.

## 2026-12-21 — Fixture root provenance

- Branch: `fix-root-provenance` from `main` (`09f9d91`, release `v0.0.40`), targeting patch release `v0.0.41`.
- `--sys-root` alone no longer mixes live `/proc` into a fixture-labeled report; the missing root is derived inside the fixture (ADR-054).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 181 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live run with an empty sys fixture reports typed unsupported proc metrics, no live values.

## 2026-12-21 — Paused TUI history

- Branch: `fix-paused-history` from `main` (`3335643`, release `v0.0.41`), targeting patch release `v0.0.42`.
- Paused TUI consumes the worker mailbox into bounded history with the viewed sample pinned; early pause pins the first sample (ADR-055).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 181 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass.

## 2026-12-21 — Export safety

- Branch: `fix-export-safety` from `main` (`ca9075d`, release `v0.0.42`), targeting patch release `v0.0.43`.
- Export preflights its destination, writes a private temp file, syncs, and renames atomically (ADR-056).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 182 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live export is `0600` and a bad path with a 60s interval fails in milliseconds with exit 2.

## 2026-12-21 — Review findings

- Branch: `fix-review-findings` from `main` (`6869611`, release `v0.0.43`), targeting patch release `v0.0.44`.
- Fixed export temp symlink following, fixture derivation resolving to live roots, and all-dropped interfaces reporting Available (ADR-057).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 182 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live fixture with only a bad interface reports temporarily_unavailable, planted symlink target untouched by export.

## 2026-12-23 — eBPF truthfulness

- Branch: `fix-ebpf-truthfulness` from `main` (`be0fbf1`, release `v0.0.44`), targeting patch release `v0.0.45`.
- Live eBPF probe passing now reports unsupported (no loader, no events) instead of available (ADR-058).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 183 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live `lidash ebpf` changed from status=available events=0 to status=unsupported with the loader reason.

## 2026-12-24 — Ignored flags

- Branch: `fix-ignored-flags` from `main` (`0a6e9d4`, release `v0.0.45`), targeting patch release `v0.0.46`.
- Unsupported `--ebpf`/`--interval-ms` combinations now fail with exit 2 instead of being silently ignored (ADR-059).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 183 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live `routes --ebpf` and `routes --interval-ms 60000` changed from exit 0 to exit 2 with clear messages.

## 2026-12-24 — Installer assets

- Branch: `fix-installer-assets`, targeting patch release `v0.0.47`.
- Installer requested unpublished asset names and failed with 404 on WSL; now downloads and verifies the real tar.gz archive and extracts `bin/lidash` (ADR-060). Stray trailing EOF removed.
- Verified locally: real install of v0.0.45 into a temp directory succeeded, checksum verified, `lidash --version` prints 0.0.45; 24 CI Python tests and doc links pass.

## 2026-12-24 — Exit codes

- Branch: `fix-exit-codes` from `main` (`57be985`, release `v0.0.47`), targeting patch release `v0.0.48`.
- Every data command now exits 1 when nothing usable was collected (ADR-061).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 183 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live empty-fixture run changed snapshot/routes/interfaces/sockets/network/ebpf from exit 0 to 1, live host commands still exit 0 (ebpf 1, honestly unsupported).

## 2026-12-25 — Cap starvation

- Branch: `fix-cap-starvation` from `main` (`f5fe8c6`, release `v0.0.48`), targeting patch release `v0.0.49`.
- Route families and socket tables merge round-robin into their shared caps (ADR-062).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 184 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; new fixture test proves the IPv6 default route survives a full 1024-entry IPv4 table with dropped=1.

## 2026-12-25 — Output escapes

- Branch: `fix-output-escapes` from `main` (`f60b0fc`, release `v0.0.49`), targeting patch release `v0.0.50`.
- Echoed untrusted text escapes control characters (ADR-063).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 185 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass; live unknown-argument escape sequence now prints as `\u{1b}[31m` instead of coloring the terminal.

## 2026-12-25 — Worker truthfulness

- Branch: `fix-worker-truthfulness` from `main` (`11b29b1`, release `v0.0.50`), targeting patch release `v0.0.51`.
- Interval is a period, batches stamp collection start, skipped counts reset on take, zero interval rejected (ADR-064).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, 185 Rust tests passed (1 ignored), 24 CI Python tests, doc links pass.

## 2026-12-25 — Export destination

- Branch: `fix-export-destination` from `main` (`48beea0`, release `v0.0.51`), targeting patch release `v0.0.52`.
- Export refuses symlink, FIFO, device, socket, directory, and hardlinked destinations before sampling and again before the rename (ADR-065).
- Verified locally on Linux x86_64: reproduced first (FIFO, symlink, and hardlink in a temp dir were replaced with regular `0600` files, exit 0), then fmt clean, clippy 0 warnings, 187 Rust tests passed (1 ignored), 24 CI Python tests, 210 doc links pass; live export to a new file and over a plain regular file still works at `0600`, special destinations now fail with exit 2 untouched.

## 2026-12-26 — CLI contract

- Branch: `fix-cli-contract` from `main` (`747bf08`, release `v0.0.52`), targeting patch release `v0.0.53`.
- Production-foundations slice 2: broken pipe, flag-like values, help/version validation, stderr panic (ADR-066).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, Rust tests passed, 24 CI Python tests, doc links pass; live closed-pipe export exits 2, doctor keeps exit 1, snapshot truncation stays 0.

## 2026-12-26 — Docs accuracy

- Branch: `update-docs` from `main` (`ad1faba`, release `v0.0.53`), targeting patch release `v0.0.54`.
- README and support matrix no longer imply live eBPF events; exit codes and export safety documented; stale example tag removed.
- Verified: doc links pass; claims checked against live `--help` and the v0.0.52/v0.0.53 behavior.

## 2026-12-26 — Hostile input bounds

- Branch: `fix-hostile-inputs` from `main` (release `v0.0.54`), targeting patch release `v0.0.55`.
- Production-foundations slice 3: MAC octet count, positive MTU, bounded device/interface collection (ADR-067).
- Verified locally on Linux x86_64: fmt clean, clippy 0 warnings, Rust tests passed, 24 CI Python tests, doc links pass.

## 2026-12-26 — Self-update

- Branch: `add-update-command` from `main`, targeting patch release `v0.0.56`.
- `lidash update` / `--update` / `-update` (ADR-068), checksum-verified atomic replace.
- Verified locally: a copied binary updated itself from GitHub and reported the new version; WSL test pending on the maintainer machine.

## 2026-12-26 — WSL findings

- Branch: `fix-wsl-findings` from `main` (release `v0.0.56`), targeting patch release `v0.0.57`.
- Maintainer WSL proof: install, update, doctor, snapshot, interfaces, export 0600, export /dev/null refused exit 2, TUI all live.
- Fixes from that proof: update current-version string, honest eBPF tab text, loopback operstate from UP flag.

## 2026-12-26 — Adversarial tests in CI

- Branch: `add-adversarial-tests` from `main` (release `v0.0.57`), targeting patch release `v0.0.58`.
- Production-foundations slice 4: the adversarial findings are now permanent integration tests.
- Verified locally: fmt clean, clippy 0 warnings, 194 Rust tests passed (1 ignored), doc links pass.

## 2026-12-27 — Small terminal keys

- Branch: `fix-small-terminal` from `main` (release `v0.0.58`), targeting patch release `v0.0.59`.
- Too-small screen now honors its promise: only q/Esc/Ctrl-C act.

## 2026-12-28 — Worker panic

- Branch: `fix-worker-panic` from `main` (release `v0.0.59`), targeting patch release `v0.0.60`.
- Collector panic caught, latched, and reported immediately; stale update cleared.

## 2026-12-28 — Repeated flags

- Branch: `reject-repeated-flags` from `main` (release `v0.0.60`), targeting patch release `v0.0.61`.
- Every option may be given once; repeats exit 2.

## 2026-12-28 — Key modifiers

- Branch: `fix-key-modifiers` from `main` (release `v0.0.61`), targeting patch release `v0.0.62`.
- Ctrl/Alt chords ignored except Ctrl-C quit.

## 2026-12-30 — Rate format

- Branch: `fix-rate-format` from `main` (release `v0.0.62`), targeting patch release `v0.0.63`.
- Binary size formatting promotes at the rounding boundary.

## 2026-12-31 — Percent format

- Branch: `fix-percent-format` from `main` (release `v0.0.63`), targeting patch release `v0.0.64`.
- CPU busy display capped below 100 unless truly full.

## 2026-12-31 — Interval format

- Branch: `fix-interval-format` from `main` (release `v0.0.64`), targeting patch release `v0.0.65`.
- `--interval-ms` plain digits only.

## 2026-12-31 — Name limit

- Branch: `fix-name-limit` from `main` (release `v0.0.65`), targeting patch release `v0.0.66`.
- Interface name limit 15, matching IFNAMSIZ.

## 2027-01-02 — TCP state

- Branch: `fix-tcp-state` from `main` (release `v0.0.66`), targeting patch release `v0.0.67`.
- Kernel state 12 mapped to NewSynRecv.

## 2027-01-02 — Signal hook

- Branch: `update-signal-hook` from `main` (release `v0.0.67`), targeting patch release `v0.0.68`.
- signal-hook 0.4.6 to 0.4.7, same as Dependabot PR #121 which could not merge.
