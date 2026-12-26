use super::*;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use std::fs;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
struct Fixture(PathBuf);

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lidb-collect-{}-{}",
            std::process::id(),
            FIXTURE_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn baseline(&self) {
        self.write("stat", "cpu 100 20 30 400 50 10 10 5 60 10\ncpu0 0 0 0 0\n");
        self.write(
            "meminfo",
            "MemTotal: 1024 kB\nMemAvailable: 256 kB\nSwapTotal: 32 kB\nSwapFree: 8 kB\n",
        );
        self.write("loadavg", "0.10 0.20 0.30 1/10 1234\n");
        self.write("uptime", "123.45 250.00\n");
        self.write("net/dev", &network_line("eth0", 100, 200));
        self.write("diskstats", "8 0 sda 1 0 10 0 1 0 20 0 0 0 0\n");
        for kind in ["cpu", "memory", "io"] {
            self.write(
                &format!("pressure/{kind}"),
                "some avg10=1.20 avg60=0.50 avg300=0.20 total=123\n",
            );
        }
    }
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn network_line(name: &str, rx: u64, tx: u64) -> String {
    format!(
        "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\n{name}: {rx} 0 0 0 0 0 0 0 {tx} 0 0 0 0 0 0 0\n"
    )
}

#[test]
fn network_error_fields_are_directional_exact_and_strict() {
    // All columns differ to detect a bytes/packets/fifo/carrier index mix-up.
    let text = "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\n vpn+prod: 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115\n";
    let devices = parse::network(text).unwrap();
    let counters = &devices["vpn%2Bprod"];
    assert_eq!(counters.bytes.0, [100, 108]);
    assert_eq!(counters.errors, [102, 110]);
    assert_eq!(counters.drops, [103, 111]);
    for index in [2, 3, 10, 11] {
        let mut fields = ["0"; 16];
        fields[index] = "18446744073709551615";
        let text = format!(
            "{}eth0: {}\n",
            text.lines().take(2).collect::<Vec<_>>().join("\n") + "\n",
            fields.join(" ")
        );
        let devices = parse::network(&text).unwrap();
        let counters = &devices["eth0"];
        let observed = [
            counters.errors[0],
            counters.drops[0],
            counters.errors[1],
            counters.drops[1],
        ];
        assert_eq!(
            observed.iter().filter(|value| **value == u64::MAX).count(),
            1
        );
        for invalid in ["-1", "NaN", "1.5", "18446744073709551616"] {
            fields[index] = invalid;
            let malformed = format!(
                "Inter-| Receive | Transmit\n face |bytes\n eth0: {}\n",
                fields.join(" ")
            );
            assert!(
                parse::network(&malformed).is_err(),
                "column {index}: {invalid}"
            );
        }
    }
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn network_errors_are_raw_first_sample_counts_with_source_failure_isolation() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fixture.baseline();
    fixture.write("net/dev", "Inter-| Receive | Transmit\n face |bytes\n vpn+prod: 100 0 7 18446744073709551615 0 0 0 0 200 0 9 0 0 0 0 0\n");
    let mut collector = LinuxCollector::new(&fixture.0);
    let first = collector.sample_at(1_000_000_000);
    for (suffix, expected) in [
        ("rx.errors", 7),
        ("rx.drops", u64::MAX),
        ("tx.errors", 9),
        ("tx.drops", 0),
    ] {
        let name = format!("network.vpn%2Bprod.{suffix}");
        let observation = first.get(&name).unwrap();
        assert_eq!(exact(&first, &name), expected);
        assert_eq!(observation.unit(), Unit::Count);
        assert_eq!(observation.source(), "proc.net.dev");
        assert_eq!(observation.monotonic_ns(), first.monotonic_ns());
    }
    assert_eq!(
        state(&first, "network.vpn%2Bprod.rx.bytes_per_second").name(),
        "temporarily_unavailable"
    );
    fixture.write("net/dev", "Inter-| Receive | Transmit\n face |bytes\n vpn+prod: 160 0 1 2 0 0 0 0 280 0 3 4 0 0 0 0\n");
    let next = collector.sample_at(3_000_000_000);
    assert_eq!(exact(&next, "network.vpn%2Bprod.rx.errors"), 1);
    assert_eq!(exact(&next, "network.vpn%2Bprod.rx.drops"), 2);
    assert_eq!(
        fractional(&next, "network.vpn%2Bprod.rx.bytes_per_second"),
        30.0
    );
    fixture.write(
        "net/dev",
        "Inter-| Receive | Transmit\n face |bytes\n eth0: 1 0 invalid 0 0 0 0 0 2 0 0 0 0 0 0 0\n",
    );
    let malformed = collector.sample_at(4_000_000_000);
    assert_eq!(state(&malformed, "network.state").name(), "error");
    assert!(!malformed
        .metrics()
        .iter()
        .any(|metric| metric.name().ends_with(".errors") || metric.name().ends_with(".drops")));
    assert_eq!(exact(&malformed, "memory.total.bytes"), 1024 * 1024);
    fs::remove_file(fixture.0.join("net/dev")).unwrap();
    let missing = collector.sample_at(5_000_000_000);
    assert_eq!(state(&missing, "network.state").name(), "unsupported");
    assert!(missing.get("network.vpn%2Bprod.rx.errors").is_none());
    fixture.baseline();
    let recovered = collector.sample_at(6_000_000_000);
    assert_eq!(exact(&recovered, "network.eth0.rx.errors"), 0);
    assert_eq!(
        state(&recovered, "network.eth0.rx.bytes_per_second").name(),
        "temporarily_unavailable"
    );
    let path = fixture.0.join("net/dev");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        eprintln!("network permission fixture bypassed by the test runner");
        return;
    }
    let denied = collector.sample_at(7_000_000_000);
    assert_eq!(state(&denied, "network.state").name(), "permission_denied");
    assert!(denied.get("network.eth0.rx.errors").is_none());
    assert_eq!(exact(&denied, "memory.total.bytes"), 1024 * 1024);
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn maximum_device_batch_includes_all_error_counts_without_drops() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut network = network_line(&"n".repeat(100), 1, 2);
    let mut disk = format!("8 0 {} 1 0 1 0 1 0 1 0 0 0 0\n", "d".repeat(100));
    for index in 1..MAX_DEVICES {
        network.push_str(&format!("eth{index}: 1 0 2 3 0 0 0 0 4 0 5 6 0 0 0 0\n"));
        disk.push_str(&format!("8 {index} disk{index} 1 0 1 0 1 0 1 0 0 0 0\n"));
    }
    fixture.write("net/dev", &network);
    fixture.write("diskstats", &disk);
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(snapshot.metrics().len(), 794);
    assert_eq!(snapshot.dropped_metrics(), 0);
    assert_eq!(exact(&snapshot, "network.eth63.tx.drops"), 6);
    assert_eq!(exact(&snapshot, "network.state"), 64);
    assert!(snapshot
        .metrics()
        .iter()
        .all(|metric| metric.name().len() <= 128));
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn state<'a>(snapshot: &'a Snapshot, name: &str) -> &'a State {
    snapshot.get(name).unwrap().state()
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn exact(snapshot: &Snapshot, name: &str) -> u64 {
    match state(snapshot, name) {
        MetricState::Available(MetricValue::Integer(value)) => *value,
        other => panic!("expected exact value for {name}, received {other:?}"),
    }
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn fractional(snapshot: &Snapshot, name: &str) -> f64 {
    state(snapshot, name).available_value().unwrap().as_f64()
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn fixture_sources_have_exact_values_and_common_timestamps() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut collector = LinuxCollector::new(&fixture.0);
    let snapshot = collector.sample_at(1_000_000_000);
    assert_eq!(snapshot.mode(), SnapshotMode::Fixture);
    assert_eq!(exact(&snapshot, "cpu.guest.ticks"), 60);
    assert_eq!(exact(&snapshot, "memory.total.bytes"), 1024 * 1024);
    assert_eq!(exact(&snapshot, "memory.available.bytes"), 256 * 1024);
    assert_eq!(exact(&snapshot, "memory.used.bytes"), 768 * 1024);
    assert_eq!(exact(&snapshot, "swap.used.bytes"), 24 * 1024);
    assert_eq!(exact(&snapshot, "disk.sda.read.bytes"), 10 * 512);
    assert_eq!(exact(&snapshot, "network.eth0.tx.bytes"), 200);
    assert_eq!(fractional(&snapshot, "load.5m"), 0.20);
    assert_eq!(fractional(&snapshot, "uptime.seconds"), 123.45);
    assert_eq!(
        fractional(&snapshot, "pressure.cpu.some.avg10.percent"),
        1.20
    );
    for name in [
        "cpu.busy.percent",
        "network.eth0.rx.bytes_per_second",
        "disk.sda.read.bytes_per_second",
    ] {
        assert_eq!(state(&snapshot, name).name(), "temporarily_unavailable");
    }
    assert!(snapshot
        .metrics()
        .iter()
        .all(|metric| metric.monotonic_ns() == 1_000_000_000));
    assert_eq!(snapshot.dropped_metrics(), 0);
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn cpu_and_transfer_deltas_exclude_guest_double_counting_and_iowait() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut collector = LinuxCollector::new(&fixture.0);
    collector.sample_at(1_000_000_000);
    // Busy delta: 20+10+10+5+5+10=60. Idle+iowait delta: 20+20=40.
    // Guest ticks are included in user/nice; adding them would give 66.6%.
    fixture.write("stat", "cpu 120 30 40 420 70 15 15 15 80 30\n");
    fixture.write("net/dev", &network_line("eth0", 160, 280));
    fixture.write("diskstats", "8 0 sda 2 0 14 0 2 0 26 0 0 0 0\n");
    let snapshot = collector.sample_at(3_000_000_000);
    assert_eq!(fractional(&snapshot, "cpu.busy.percent"), 60.0);
    assert_eq!(
        fractional(&snapshot, "network.eth0.rx.bytes_per_second"),
        30.0
    );
    assert_eq!(
        fractional(&snapshot, "network.eth0.tx.bytes_per_second"),
        40.0
    );
    assert_eq!(
        fractional(&snapshot, "disk.sda.read.bytes_per_second"),
        1024.0
    );
    assert_eq!(
        fractional(&snapshot, "disk.sda.write.bytes_per_second"),
        1536.0
    );
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn counter_resets_and_gaps_clear_rates_without_fabricating_zero() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut collector = LinuxCollector::new(&fixture.0);
    collector.sample_at(1_000_000_000);
    fixture.write("stat", "cpu 1 1 1 1 1 1 1 1 0 0\n");
    fixture.write("net/dev", &network_line("eth0", 5, 10));
    let reset = collector.sample_at(2_000_000_000);
    assert_eq!(state(&reset, "cpu.busy.percent").name(), "error");
    assert_eq!(
        state(&reset, "network.eth0.rx.bytes_per_second").name(),
        "error"
    );
    assert_eq!(exact(&reset, "network.eth0.rx.bytes"), 5);
    fixture.write("stat", "cpu 2 2 2 2 2 2 2 2 0 0\n");
    fixture.write("net/dev", &network_line("eth0", 15, 20));
    let recovered = collector.sample_at(3_000_000_000);
    assert_eq!(fractional(&recovered, "cpu.busy.percent"), 75.0);
    assert_eq!(
        fractional(&recovered, "network.eth0.rx.bytes_per_second"),
        10.0
    );
    fixture.write("stat", "cpu malformed\n");
    fs::remove_file(fixture.0.join("net/dev")).unwrap();
    let missing = collector.sample_at(4_000_000_000);
    assert_eq!(state(&missing, "cpu.user.ticks").name(), "error");
    assert_eq!(state(&missing, "network.state").name(), "unsupported");
    assert_eq!(exact(&missing, "memory.total.bytes"), 1024 * 1024);
    fixture.baseline();
    let fresh = collector.sample_at(5_000_000_000);
    assert_eq!(
        state(&fresh, "cpu.busy.percent").name(),
        "temporarily_unavailable"
    );
    assert_eq!(
        state(&fresh, "network.eth0.rx.bytes_per_second").name(),
        "temporarily_unavailable"
    );
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn missing_memavailable_has_no_free_memory_substitution() {
    let fixture = Fixture::new();
    fixture.write(
        "meminfo",
        "MemTotal: 1024 kB\nMemFree: 100 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
    );
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(
        state(&snapshot, "memory.available.bytes").name(),
        "unsupported"
    );
    assert_eq!(
        state(&snapshot, "memory.used.bytes").available_value(),
        None
    );
    assert_eq!(exact(&snapshot, "swap.used.bytes"), 0);
    assert_eq!(
        state(&snapshot, "pressure.cpu.some.avg10.percent").name(),
        "unsupported"
    );
    fixture.write("meminfo", "MemTotal: 1 kB\nMemAvailable: 2 kB\n");
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "memory.used.bytes").name(), "error");
}

#[test]
fn negative_malformed_nonfinite_and_overflow_inputs_are_rejected() {
    for text in [
        "cpu -1 1 1 1",
        "cpu 18446744073709551616 0 0 0",
        "cpu 18446744073709551615 1 0 0",
        "cpu 1 2",
        "cpu 1 2 3 4\ncpu 1 2 3 4",
    ] {
        assert!(parse::cpu(text).is_err(), "{text}");
    }
    for text in [
        "-1 0 0 0/1 1",
        "NaN 0 0 0/1 1",
        "inf 0 0 0/1 1",
        "0 0 0 2/1 1",
        "0 0 0 0/1 1 extra",
    ] {
        assert!(parse::load(text).is_err(), "{text}");
    }
    for text in ["-0 1", "-1 1", "NaN 1", "0", "0 1 extra"] {
        assert!(parse::uptime(text).is_err(), "{text}");
    }
    for text in [
        "MemTotal: -1 kB",
        "MemTotal: 18446744073709551615 kB",
        "MemTotal: 1 MB",
        "MemTotal: 1 kB\nMemTotal: 2 kB",
        "MemTotal 1 kB",
    ] {
        assert_eq!(parse::memory(text)["MemTotal"].name(), "error");
    }
    assert!(parse::disks("8 0 sda 1 0 18446744073709551615 0 1 0 0 0 0 0 0").is_err());
    assert!(parse::disks("8 0 sda 1 0 -1 0 1 0 0 0 0 0 0").is_err());
    for text in [
        "some avg10=101 avg60=0 avg300=0 total=0",
        "some avg10=NaN avg60=0 avg300=0 total=0",
        "some avg10=0 avg60=0 avg60=0 total=0",
        "some avg10=0 avg60=0 avg300=0 total=-1",
    ] {
        assert!(parse::pressure(text).is_err(), "{text}");
    }
}

#[test]
fn device_counts_duplicates_and_names_are_bounded() {
    let network = network_line("eth0", u64::MAX, 0);
    assert_eq!(
        parse::network(&network).unwrap()["eth0"].bytes.0[0],
        u64::MAX
    );
    for name in ["bad/name", "bad name", "bad\u{1b}[2J", "a:b"] {
        assert!(parse::network(&network_line(name, 1, 2)).is_err());
    }
    let mut network = network_line("eth0", 1, 2);
    network.push_str("eth0: 1 0 0 0 0 0 0 0 2 0 0 0 0 0 0 0\n");
    assert!(parse::network(&network).is_err());
    let mut disks = String::new();
    for index in 0..MAX_DEVICES {
        disks.push_str(&format!("8 {index} disk{index} 1 0 1 0 1 0 1 0 0 0 0\n"));
    }
    assert_eq!(parse::disks(&disks).unwrap().len(), MAX_DEVICES);
    disks.push_str("8 99 overflow 1 0 1 0 1 0 1 0 0 0 0\n");
    // Oversized tables degrade: first devices kept, excess skipped.
    assert_eq!(parse::disks(&disks).unwrap().len(), MAX_DEVICES);

    let punctuation = network_line("eth+0", 1, 2);
    assert!(parse::network(&punctuation)
        .unwrap()
        .contains_key("eth%2B0"));
    let percent = network_line("eth%2B0", 1, 2);
    assert!(parse::network(&percent).unwrap().contains_key("eth%252B0"));
    let disk = "8 0 cciss!c0d0 1 0 1 0 1 0 1 0 0 0 0";
    assert!(parse::disks(disk).unwrap().contains_key("cciss%21c0d0"));
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn kernel_valid_punctuation_preserves_other_device_observations() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut network = network_line("eth0", 1, 2);
    network.push_str("vpn+prod: 3 0 0 0 0 0 0 0 4 0 0 0 0 0 0 0\n");
    network.push_str("vpn%2Bprod: 5 0 0 0 0 0 0 0 6 0 0 0 0 0 0 0\n");
    network.push_str("vpn@prod: 7 0 0 0 0 0 0 0 8 0 0 0 0 0 0 0\n");
    fixture.write("net/dev", &network);
    fixture.write(
        "diskstats",
        "8 0 sda 1 0 10 0 1 0 20 0 0 0 0\n8 1 cciss!c0d0 1 0 30 0 1 0 40 0 0 0 0\n",
    );
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(exact(&snapshot, "network.state"), 4);
    assert_eq!(exact(&snapshot, "network.eth0.rx.bytes"), 1);
    assert_eq!(exact(&snapshot, "network.vpn%2Bprod.rx.bytes"), 3);
    assert_eq!(exact(&snapshot, "network.vpn%252Bprod.rx.bytes"), 5);
    assert_eq!(exact(&snapshot, "network.vpn%40prod.rx.bytes"), 7);
    assert_eq!(exact(&snapshot, "disk.state"), 2);
    assert_eq!(exact(&snapshot, "disk.sda.read.bytes"), 10 * 512);
    assert_eq!(exact(&snapshot, "disk.cciss%21c0d0.read.bytes"), 30 * 512);

    let mut network = network_line(&"n".repeat(100), 1, 2);
    network.push_str("\u{03BB}: 3 0 0 0 0 0 0 0 4 0 0 0 0 0 0 0\n");
    fixture.write("net/dev", &network);
    fixture.write(
        "diskstats",
        &format!("8 0 {} 1 0 10 0 1 0 20 0 0 0 0\n", "d".repeat(100)),
    );
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(exact(&snapshot, "network.state"), 2);
    assert_eq!(exact(&snapshot, "disk.state"), 1);
    assert_eq!(
        snapshot
            .metrics()
            .iter()
            .map(|metric| metric.name().len())
            .max(),
        Some(128)
    );
    assert!(snapshot
        .metrics()
        .iter()
        .all(|metric| metric.name().is_ascii()));
}

#[test]
fn older_cpu_fields_and_zero_intervals_remain_explicit() {
    let older = parse::cpu("cpu 1 2 3 4").unwrap();
    assert_eq!(cpu_busy(None, &older).name(), "unsupported");
    let current = parse::cpu("cpu 1 2 3 4 5 6 7 8 0 0").unwrap();
    assert_eq!(
        cpu_busy(Some(&current), &current).name(),
        "temporarily_unavailable"
    );
    let counters = TransferCounters([1, 2]);
    let previous = Some((1, BTreeMap::from([("eth0".into(), counters.clone())])));
    assert_eq!(
        transfer_rates(&previous, 1, "eth0", &counters)[0].name(),
        "temporarily_unavailable"
    );

    let previous = parse::cpu("cpu 0 0 0 0 0 0 0 0 0 0").unwrap();
    let current = parse::cpu("cpu 12563368808249168529 0 0 0 0 0 0 0 0 0").unwrap();
    assert_eq!(cpu_busy(Some(&previous), &current), number(100.0));

    for key in ["avg10", "avg60", "avg300", "total"] {
        let duplicate = format!("some avg10=1 avg60=2 avg300=3 total=4 {key}=5");
        assert!(parse::pressure(&duplicate).is_err());
        let incomplete = format!("some {key}=1");
        assert!(parse::pressure(&incomplete).is_err());
    }
    assert_eq!(parse::memory("")["MemTotal"].name(), "error");
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn nonadvancing_batch_clocks_do_not_publish_rates() {
    let fixture = Fixture::new();
    fixture.baseline();
    let mut collector = LinuxCollector::new(&fixture.0);
    collector.sample_at(2_000_000_000);
    fixture.write("stat", "cpu 120 30 40 420 70 15 15 15 80 30\n");
    fixture.write("net/dev", &network_line("eth0", 160, 280));
    for timestamp in [2_000_000_000, 1_000_000_000] {
        let snapshot = collector.sample_at(timestamp);
        for name in ["cpu.busy.percent", "network.eth0.rx.bytes_per_second"] {
            assert_eq!(state(&snapshot, name).name(), "temporarily_unavailable");
        }
        assert_eq!(exact(&snapshot, "cpu.user.ticks"), 120);
    }
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn reads_reject_oversized_terminal_and_symlink_inputs() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    fixture.baseline();
    fixture.write("stat", &"x".repeat(MAX_SOURCE_BYTES + 1));
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "cpu.user.ticks").name(), "error");
    fixture.write("stat", "cpu 1 2 3 4\u{1b}[2J");
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "cpu.user.ticks").name(), "error");
    fs::remove_file(fixture.0.join("stat")).unwrap();
    symlink("/proc/stat", fixture.0.join("stat")).unwrap();
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "cpu.user.ticks").name(), "error");
    fs::remove_dir_all(fixture.0.join("net")).unwrap();
    symlink("/proc/net", fixture.0.join("net")).unwrap();
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "network.state").name(), "error");
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn fifo_sources_are_rejected_without_waiting_for_a_writer() {
    let fixture = Fixture::new();
    let status = std::process::Command::new("mkfifo")
        .arg(fixture.0.join("stat"))
        .status()
        .expect("Linux fixture tests require mkfifo");
    assert!(status.success());
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(state(&snapshot, "cpu.user.ticks").name(), "error");
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn denied_file_does_not_prevent_other_sources_from_being_collected() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fixture.baseline();
    let path = fixture.0.join("stat");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // A root/capability-enabled test runner can bypass the fixture denial.
        // The deterministic permission mapping test still covers that branch.
        eprintln!(
            "permission fixture bypassed by the test runner; filesystem denial not exercised"
        );
        return;
    }
    let snapshot = LinuxCollector::new(&fixture.0).sample();
    assert_eq!(
        state(&snapshot, "cpu.user.ticks").name(),
        "permission_denied"
    );
    assert_eq!(state(&snapshot, "cpu.busy.percent").available_value(), None);
    assert_eq!(exact(&snapshot, "memory.total.bytes"), 1024 * 1024);
    assert_eq!(exact(&snapshot, "network.eth0.rx.bytes"), 100);
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn live_linux_smoke_reads_real_proc_and_batches_share_a_clock() {
    let mut collector = LinuxCollector::new("/proc");
    let first = collector.sample();
    assert_eq!(first.mode(), SnapshotMode::Live);
    assert!(exact(&first, "memory.total.bytes") > 0);
    assert!(exact(&first, "cpu.user.ticks") > 0);
    assert!(fractional(&first, "uptime.seconds") > 0.0);
    assert!(first
        .metrics()
        .iter()
        .all(|metric| metric.monotonic_ns() == first.monotonic_ns()));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let second = collector.sample();
    assert!(second.monotonic_ns() > first.monotonic_ns());
    assert!((0.0..=100.0).contains(&fractional(&second, "cpu.busy.percent")));
    assert!(second.collection_duration_ns() > 0);
    assert_eq!(
        LinuxCollector::new("/proc")
            .with_fixture_mode()
            .sample()
            .mode(),
        SnapshotMode::Fixture
    );
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn fixture_route_collection_reads_v4_and_v6_tables() {
    let fixture = Fixture::new();
    fixture.baseline();
    fixture.write(
        "net/route",
        "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n",
    );
    fixture.write(
        "net/ipv6_route",
        "20010db8000100000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000000 00000000 00000001 eth0\n",
    );
    let collector = LinuxCollector::new(&fixture.0);
    let routes = collector.routes();
    assert_eq!(
        routes.v4_status,
        lidb_core::network::SourceAvailability::Available
    );
    assert_eq!(
        routes.v6_status,
        lidb_core::network::SourceAvailability::Available
    );
    assert_eq!(
        routes.consolidated_status(),
        lidb_core::network::SourceAvailability::Available
    );
    assert_eq!(routes.routes.len(), 2);
    assert_eq!(routes.dropped_routes, 0);
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn live_linux_smoke_reads_real_routes() {
    let collector = LinuxCollector::new("/proc");
    let routes = collector.routes();
    assert_eq!(routes.mode, SnapshotMode::Live);
    assert_eq!(routes.schema_version, "0.1");
    assert_eq!(routes.clock_source, "collector_monotonic");
    assert_eq!(routes.v4_source, "procfs/net/route");
    assert_eq!(routes.v6_source, "procfs/net/ipv6_route");
    assert!(matches!(
        routes.consolidated_status(),
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn live_linux_smoke_reads_real_sockets() {
    let collector = LinuxCollector::new("/proc");
    let sockets = collector.sockets();
    assert_eq!(sockets.mode, SnapshotMode::Live);
    assert_eq!(sockets.schema_version, "0.1");
    assert_eq!(sockets.clock_source, "collector_monotonic");
    assert_eq!(sockets.tcp_v4_source, "procfs/net/tcp");
    assert_eq!(sockets.tcp_v6_source, "procfs/net/tcp6");
    assert_eq!(sockets.udp_v4_source, "procfs/net/udp");
    assert_eq!(sockets.udp_v6_source, "procfs/net/udp6");
    assert!(matches!(
        sockets.consolidated_status(),
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn live_linux_smoke_reads_real_interfaces() {
    let collector = LinuxCollector::new("/proc");
    let ifaces = collector.interfaces();
    assert_eq!(ifaces.mode, SnapshotMode::Live);
    assert_eq!(ifaces.schema_version, "0.1");
    assert_eq!(ifaces.clock_source, "collector_monotonic");
    assert_eq!(ifaces.source, "sysfs/class/net");
    assert!(matches!(
        ifaces.status,
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
}

#[test]
fn routes_and_snapshots_use_one_collector_clock() {
    let mut collector = LinuxCollector::new("/nonexistent-lidb-fixture");
    collector.started = Instant::now() - std::time::Duration::from_secs(1);
    let before = collector.sample();
    let routes = collector.routes();
    let after = collector.sample();
    assert_eq!(routes.mode, SnapshotMode::Fixture);
    assert!(before.monotonic_ns() <= routes.monotonic_ns);
    assert!(routes.monotonic_ns <= after.monotonic_ns());
    assert!(routes.collection_duration_ns <= after.monotonic_ns() - routes.monotonic_ns);
}

#[test]
fn sockets_and_snapshots_use_one_collector_clock() {
    let mut collector = LinuxCollector::new("/nonexistent-lidb-fixture");
    collector.started = Instant::now() - std::time::Duration::from_secs(1);
    let before = collector.sample();
    let sockets = collector.sockets();
    let after = collector.sample();
    assert_eq!(sockets.mode, SnapshotMode::Fixture);
    assert!(before.monotonic_ns() <= sockets.monotonic_ns);
    assert!(sockets.monotonic_ns <= after.monotonic_ns());
    assert!(sockets.collection_duration_ns <= after.monotonic_ns() - sockets.monotonic_ns);
}

#[test]
fn interfaces_and_snapshots_use_one_collector_clock() {
    let mut collector = LinuxCollector::new("/nonexistent-lidb-fixture");
    collector.started = Instant::now() - std::time::Duration::from_secs(1);
    let before = collector.sample();
    let ifaces = collector.interfaces();
    let after = collector.sample();
    assert_eq!(ifaces.mode, SnapshotMode::Fixture);
    assert!(before.monotonic_ns() <= ifaces.monotonic_ns);
    assert!(ifaces.monotonic_ns <= after.monotonic_ns());
    assert!(ifaces.collection_duration_ns <= after.monotonic_ns() - ifaces.monotonic_ns);
}

#[test]
fn network_and_snapshots_use_one_collector_clock() {
    let mut collector = LinuxCollector::new("/nonexistent-lidb-fixture");
    collector.started = Instant::now() - std::time::Duration::from_secs(1);
    let before = collector.sample();
    let net = collector.network();
    let after = collector.sample();
    assert_eq!(net.mode(), SnapshotMode::Fixture);
    assert_eq!(net.schema_version(), "0.1");
    assert_eq!(net.clock_source(), "collector_monotonic");
    assert!(before.monotonic_ns() <= net.monotonic_ns());
    assert!(net.monotonic_ns() <= after.monotonic_ns());
    assert!(net.collection_duration_ns() <= after.monotonic_ns() - net.monotonic_ns());
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn live_linux_smoke_reads_real_network() {
    let collector = LinuxCollector::new("/proc");
    let net = collector.network();
    assert_eq!(net.mode(), SnapshotMode::Live);
    assert_eq!(net.schema_version(), "0.1");
    assert_eq!(net.clock_source(), "collector_monotonic");
    assert!(matches!(
        net.interfaces_status(),
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
    assert!(matches!(
        net.routes_status(),
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
    assert!(matches!(
        net.sockets_status(),
        lidb_core::network::SourceAvailability::Available
            | lidb_core::network::SourceAvailability::Unsupported(_)
            | lidb_core::network::SourceAvailability::PermissionDenied(_)
    ));
}

#[test]
#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn other_platforms_report_unsupported_without_reading_fixtures() {
    let mut collector = LinuxCollector::new("/proc");
    let snapshot = collector.sample();
    assert!(snapshot
        .metrics()
        .iter()
        .all(|metric| metric.state().name() == "unsupported"));
    let routes = collector.routes();
    assert!(matches!(
        routes.consolidated_status(),
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
    let sockets = collector.sockets();
    assert!(matches!(
        sockets.consolidated_status(),
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
    let ifaces = collector.interfaces();
    assert!(matches!(
        ifaces.status,
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
    let net = collector.network();
    assert!(matches!(
        net.routes_status(),
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
    assert!(matches!(
        net.interfaces_status(),
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
    assert!(matches!(
        net.sockets_status(),
        lidb_core::network::SourceAvailability::Unsupported(_)
    ));
}
