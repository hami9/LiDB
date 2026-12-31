use crate::{
    config::Config,
    output::{mode_name, value_text},
    worker::{Update, Worker},
};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use lidb_core::{
    EbpfLifecycleEvent, EbpfReport, InterfaceRecord, MetricObservation, MetricState, MetricValue,
    NetworkReport, RouteRecord, Snapshot, SocketRecord, SourceAvailability,
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Borders, Gauge, Paragraph, Row, Table, Tabs, Wrap},
    Frame, Terminal,
};
use std::{
    collections::{BTreeMap, VecDeque},
    fmt::Write as _,
    io, panic,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

/// Active dashboard view tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// Full list of all collected host metrics.
    #[default]
    Metrics = 0,
    /// Dedicated CPU utilization and memory overview dashboard.
    CpuMemory = 1,
    /// Dedicated Network overview dashboard (interfaces, routes, sockets, namespace).
    Network = 2,
    /// Dedicated eBPF lifecycle events dashboard.
    Ebpf = 3,
}

impl Tab {
    /// All available tabs in presentation order.
    pub const ALL: [Tab; 4] = [Tab::Metrics, Tab::CpuMemory, Tab::Network, Tab::Ebpf];

    /// Cycles forward to the next tab.
    pub fn next(&self) -> Self {
        match self {
            Self::Metrics => Self::CpuMemory,
            Self::CpuMemory => Self::Network,
            Self::Network => Self::Ebpf,
            Self::Ebpf => Self::Metrics,
        }
    }

    /// Cycles backward to the previous tab.
    pub fn prev(&self) -> Self {
        match self {
            Self::Metrics => Self::Ebpf,
            Self::CpuMemory => Self::Metrics,
            Self::Network => Self::CpuMemory,
            Self::Ebpf => Self::Network,
        }
    }

    /// Full label used in wide header tab bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Metrics => "1: Metrics",
            Self::CpuMemory => "2: CPU/Mem",
            Self::Network => "3: Network",
            Self::Ebpf => "4: eBPF",
        }
    }

    /// Compact active-tab badge rendered when the header width omits the full tab strip.
    pub fn compact_badge(self) -> &'static str {
        match self {
            Self::Metrics => "[1/4 Metrics]",
            Self::CpuMemory => "[2/4 CPU/Mem]",
            Self::Network => "[3/4 Network]",
            Self::Ebpf => "[4/4 eBPF]",
        }
    }
}

/// Focusable collection subpanels on the Network overview tab (`s`/`S` cycles focus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkPanel {
    Interfaces,
    Routes,
    #[default]
    Sockets,
}

impl NetworkPanel {
    /// Cycles forward through Network panels (`Interfaces -> Routes -> Sockets -> Interfaces`).
    pub fn next(self) -> Self {
        match self {
            Self::Interfaces => Self::Routes,
            Self::Routes => Self::Sockets,
            Self::Sockets => Self::Interfaces,
        }
    }

    /// Cycles backward through Network panels.
    pub fn prev(self) -> Self {
        match self {
            Self::Interfaces => Self::Sockets,
            Self::Routes => Self::Interfaces,
            Self::Sockets => Self::Routes,
        }
    }

    /// Returns the human-readable panel heading label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Interfaces => "Interfaces",
            Self::Routes => "Routes",
            Self::Sockets => "Sockets",
        }
    }

    /// Returns the Enter-modal title prefix matching this panel.
    pub fn detail_heading(self) -> &'static str {
        match self {
            Self::Interfaces => "Interface detail",
            Self::Routes => "Route detail",
            Self::Sockets => "Socket detail",
        }
    }
}

/// Maximum number of historical updates retained in memory for TUI time-travel inspection.
pub const MAX_VIEW_HISTORY: usize = 120;

/// Maximum length (in Unicode scalar values) accepted for interactive search queries.
pub const MAX_FILTER_LEN: usize = 128;

/// Clamps a table scroll position safely into `0..len`.
fn clamp_scroll(scroll: usize, len: usize) -> usize {
    scroll.min(len.saturating_sub(1))
}

/// Returns true if `haystack` contains `needle` case-insensitively without allocating on ASCII inputs.
fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let needle_bytes = needle.as_bytes();
        return haystack
            .as_bytes()
            .windows(needle_bytes.len())
            .any(|window| window.eq_ignore_ascii_case(needle_bytes));
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// In-memory interactive state for the terminal UI.
#[derive(Default)]
pub struct View {
    pub update: Option<Update>,
    pub history: VecDeque<Update>,
    pub history_cursor: Option<usize>,
    pub paused: bool,
    pub help: bool,
    pub detail: bool,
    pub scroll: usize,
    pub iface_scroll: usize,
    pub route_scroll: usize,
    pub network_panel: NetworkPanel,
    pub text_scroll: u16,
    pub(crate) text_page_size: u16,
    pub(crate) too_small: bool,
    pub fixture: bool,
    pub tab: Tab,
    pub filter: String,
    pub filtering: bool,
}

/// Returns true if a metric observation matches the filter query string.
fn filter_matches_metric(metric: &MetricObservation<MetricValue>, needle: &str) -> bool {
    contains_case_insensitive(metric.name(), needle)
        || contains_case_insensitive(metric.source(), needle)
        || contains_case_insensitive(metric.unit().as_str(), needle)
        || contains_case_insensitive(&value_text(metric), needle)
}

/// Returns true if a network interface matches the filter query string.
fn filter_matches_interface(
    iface: &InterfaceRecord,
    snapshot: Option<&Snapshot>,
    needle: &str,
) -> bool {
    if contains_case_insensitive(iface.name(), needle)
        || contains_case_insensitive(iface.oper_state().as_str(), needle)
        || iface
            .mac_address()
            .is_some_and(|mac| contains_case_insensitive(mac, needle))
        || iface
            .flags()
            .iter()
            .any(|flag| contains_case_insensitive(flag, needle))
    {
        return true;
    }
    let mut buf = String::with_capacity(32);
    if let Some(mtu) = iface.mtu() {
        let _ = write!(buf, "{mtu}");
        if contains_case_insensitive(&buf, needle) {
            return true;
        }
    }
    if let Some(speed) = iface.speed_mbps() {
        buf.clear();
        let _ = write!(buf, "{speed} Mbps");
        if contains_case_insensitive(&buf, needle)
            || contains_case_insensitive(&format_interface_speed(Some(speed)), needle)
        {
            return true;
        }
    }
    if let Some(snap) = snapshot {
        for dir in ["rx", "tx"] {
            buf.clear();
            let _ = write!(buf, "network.{}.{dir}.bytes_per_second", iface.name());
            if let Some(obs) = find_metric(snap, &buf) {
                if contains_case_insensitive(&format_metric_rate(obs), needle)
                    || contains_case_insensitive(&value_text(obs), needle)
                {
                    return true;
                }
            }
        }
        let (err_drop, _) = interface_error_drop_summary(iface.name(), snapshot);
        if err_drop != "-" && contains_case_insensitive(&err_drop, needle) {
            return true;
        }
    }
    false
}

/// Returns true if a routing table entry matches the filter query string.
fn filter_matches_route(route: &RouteRecord, needle: &str) -> bool {
    if contains_case_insensitive(route.interface(), needle)
        || contains_case_insensitive(route.family().as_str(), needle)
    {
        return true;
    }
    let mut buf = String::with_capacity(64);
    let _ = write!(buf, "{}/{}", route.destination(), route.prefix_len());
    if contains_case_insensitive(&buf, needle) {
        return true;
    }
    let gw_text = match route.gateway() {
        Some(gw) => {
            buf.clear();
            let _ = write!(buf, "{gw}");
            buf.as_str()
        }
        None => "direct / on-link",
    };
    if contains_case_insensitive(gw_text, needle) {
        return true;
    }
    if let Some(metric) = route.metric() {
        buf.clear();
        let _ = write!(buf, "{metric}");
        if contains_case_insensitive(&buf, needle) {
            return true;
        }
    }
    if let (Some(src), Some(len)) = (route.source_prefix(), route.source_prefix_len()) {
        buf.clear();
        let _ = write!(buf, "{src}/{len}");
        if contains_case_insensitive(&buf, needle) {
            return true;
        }
    }
    false
}

/// Returns true if a socket record matches the filter query string.
fn filter_matches_socket(sock: &SocketRecord, needle: &str) -> bool {
    if contains_case_insensitive(sock.protocol().as_str(), needle)
        || contains_case_insensitive(sock.state().as_str(), needle)
        || contains_case_insensitive(sock.family().as_str(), needle)
    {
        return true;
    }
    let local = crate::output::format_socket_endpoint(sock.local_address(), sock.local_port());
    if contains_case_insensitive(&local, needle) {
        return true;
    }
    if let (Some(addr), Some(port)) = (sock.remote_address(), sock.remote_port()) {
        let remote = crate::output::format_socket_endpoint(addr, port);
        if contains_case_insensitive(&remote, needle) {
            return true;
        }
    }
    if let Some(inode) = sock.inode() {
        let mut buf = String::new();
        let _ = write!(buf, "{inode}");
        if contains_case_insensitive(&buf, needle) {
            return true;
        }
    }
    false
}

/// Returns true if an eBPF lifecycle event matches the filter query string.
fn filter_matches_ebpf(event: &EbpfLifecycleEvent, needle: &str) -> bool {
    if contains_case_insensitive(event.comm(), needle)
        || contains_case_insensitive(event.event_type().as_str(), needle)
        || contains_case_insensitive(event.family().as_str(), needle)
        || event
            .old_state()
            .is_some_and(|s| contains_case_insensitive(s.as_str(), needle))
        || event
            .new_state()
            .is_some_and(|s| contains_case_insensitive(s.as_str(), needle))
    {
        return true;
    }
    let mut buf = String::with_capacity(64);
    let _ = write!(
        buf,
        "{}\n{}:{}\n{}:{}",
        event.pid(),
        event.local_address(),
        event.local_port(),
        event.remote_address(),
        event.remote_port()
    );
    if contains_case_insensitive(&buf, needle) {
        return true;
    }
    if event.local_address().is_ipv6() || event.remote_address().is_ipv6() {
        buf.clear();
        let local =
            crate::output::format_socket_endpoint(event.local_address(), event.local_port());
        let remote =
            crate::output::format_socket_endpoint(event.remote_address(), event.remote_port());
        let _ = write!(buf, "{local}\n{remote}");
        return contains_case_insensitive(&buf, needle);
    }
    false
}

/// Returns true if a block-device Disk I/O row matches the filter query string.
fn filter_matches_disk(row: &DiskIoRow<'_>, needle: &str) -> bool {
    if contains_case_insensitive(row.device, needle) {
        return true;
    }
    for rate_obs in [row.read_rate, row.write_rate].into_iter().flatten() {
        if contains_case_insensitive(&format_metric_rate(rate_obs), needle)
            || contains_case_insensitive(&value_text(rate_obs), needle)
        {
            return true;
        }
    }
    for bytes_obs in [row.read_bytes, row.write_bytes].into_iter().flatten() {
        if contains_case_insensitive(&format_metric_bytes(bytes_obs), needle)
            || contains_case_insensitive(&value_text(bytes_obs), needle)
        {
            return true;
        }
    }
    false
}

/// Filters block-device Disk I/O rows by an optional case-insensitive substring query.
fn filter_disk_io_rows<'a>(
    rows: &[DiskIoRow<'a>],
    filter_query: Option<&str>,
) -> Vec<DiskIoRow<'a>> {
    match filter_query {
        Some(query) => rows
            .iter()
            .copied()
            .filter(|r| filter_matches_disk(r, query))
            .collect(),
        None => rows.to_vec(),
    }
}

impl View {
    /// Returns the trimmed active filter query string, or `None` when empty or whitespace-only.
    #[must_use]
    pub fn filter_display(&self) -> Option<&str> {
        let trimmed = self.filter.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    /// Returns true if an active non-empty search filter query is configured.
    #[must_use]
    pub fn is_filtered(&self) -> bool {
        self.filter_display().is_some()
    }

    /// Clears the active search filter and resets scroll offsets.
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filtering = false;
        self.reset_scrolls();
    }

    /// Resets all table and text scroll positions.
    fn reset_scrolls(&mut self) {
        self.scroll = 0;
        self.iface_scroll = 0;
        self.route_scroll = 0;
        self.text_scroll = 0;
    }

    /// Returns the current scroll offset for the active tab and Network section.
    fn active_scroll(&self) -> usize {
        if self.tab == Tab::Network {
            match self.network_panel {
                NetworkPanel::Interfaces => self.iface_scroll,
                NetworkPanel::Routes => self.route_scroll,
                NetworkPanel::Sockets => self.scroll,
            }
        } else {
            self.scroll
        }
    }

    /// Returns a mutable reference to the scroll offset for the active tab and Network section.
    fn active_scroll_mut(&mut self) -> &mut usize {
        if self.tab == Tab::Network {
            match self.network_panel {
                NetworkPanel::Interfaces => &mut self.iface_scroll,
                NetworkPanel::Routes => &mut self.route_scroll,
                NetworkPanel::Sockets => &mut self.scroll,
            }
        } else {
            &mut self.scroll
        }
    }

    /// Returns all metrics matching the active filter query, or all metrics if unfiltered.
    pub fn filtered_metrics<'a>(
        &self,
        metrics: &'a [MetricObservation<MetricValue>],
    ) -> Vec<&'a MetricObservation<MetricValue>> {
        match self.filter_display() {
            Some(query) => metrics
                .iter()
                .filter(|m| filter_matches_metric(m, query))
                .collect(),
            None => metrics.iter().collect(),
        }
    }

    /// Returns all sockets matching the active filter query, or all sockets if unfiltered.
    pub fn filtered_sockets<'a>(&self, sockets: &'a [SocketRecord]) -> Vec<&'a SocketRecord> {
        match self.filter_display() {
            Some(query) => sockets
                .iter()
                .filter(|s| filter_matches_socket(s, query))
                .collect(),
            None => sockets.iter().collect(),
        }
    }

    /// Returns all eBPF events matching the active filter query, or all events if unfiltered.
    pub fn filtered_ebpf_events<'a>(
        &self,
        events: &'a [EbpfLifecycleEvent],
    ) -> Vec<&'a EbpfLifecycleEvent> {
        match self.filter_display() {
            Some(query) => events
                .iter()
                .filter(|e| filter_matches_ebpf(e, query))
                .collect(),
            None => events.iter().collect(),
        }
    }

    /// Pushes a new update into bounded history and updates current view if live.
    pub fn push_update(&mut self, update: Update) {
        let had_history = !self.history.is_empty();
        if self.history.len() >= MAX_VIEW_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(update.clone());
        if !self.paused {
            self.update = Some(update);
            self.history_cursor = None;
        } else if let Some(cursor) = self.history_cursor {
            let max_offset = self.history.len().saturating_sub(1);
            let next_cursor = cursor.saturating_add(1);
            if next_cursor > max_offset {
                self.select_history_offset(max_offset);
            } else {
                self.history_cursor = Some(next_cursor);
            }
        } else if had_history && self.update.is_some() {
            let max_offset = self.history.len().saturating_sub(1);
            self.select_history_offset(1.min(max_offset));
        } else if self.update.is_none() {
            // Paused before the first sample: pin that first sample instead
            // of leaving the screen blank forever.
            let max_offset = self.history.len().saturating_sub(1);
            self.select_history_offset(max_offset);
        }
    }

    /// Selects a historical snapshot at `offset` steps before the latest retained sample.
    fn select_history_offset(&mut self, offset: usize) {
        let max_offset = self.history.len().saturating_sub(1);
        let bounded = offset.min(max_offset);
        self.history_cursor = Some(bounded);
        let idx = self.history.len().saturating_sub(1).saturating_sub(bounded);
        if let Some(sample) = self.history.get(idx) {
            self.update = Some(sample.clone());
        }
    }

    /// Steps backward one historical update, pausing live stream if running.
    pub fn step_history_back(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.paused = true;
        let next_offset = match self.history_cursor {
            None => 1,
            Some(curr) => curr.saturating_add(1),
        };
        self.select_history_offset(next_offset);
    }

    /// Steps forward one historical update towards latest.
    pub fn step_history_forward(&mut self) {
        if self.history.is_empty() {
            return;
        }
        if let Some(curr) = self.history_cursor {
            self.select_history_offset(curr.saturating_sub(1));
        }
    }

    /// Jumps to the oldest retained sample in history, pausing live stream.
    pub fn jump_history_oldest(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.paused = true;
        self.select_history_offset(self.history.len().saturating_sub(1));
    }

    /// Jumps to the newest retained sample in history while keeping replay paused.
    pub fn jump_history_newest(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.paused = true;
        self.select_history_offset(0);
    }

    /// Counts matching items for the active tab and Network subpanel without allocating a filtered vector.
    fn filtered_item_count(&self) -> usize {
        let query = self.filter_display();
        self.update.as_ref().map_or(0, |update| match self.tab {
            Tab::Metrics => match query {
                Some(q) => update
                    .snapshot
                    .metrics()
                    .iter()
                    .filter(|m| filter_matches_metric(m, q))
                    .count(),
                None => update.snapshot.metrics().len(),
            },
            Tab::CpuMemory => {
                let rows = collect_disk_io_rows(&update.snapshot);
                match query {
                    Some(q) => rows.iter().filter(|r| filter_matches_disk(r, q)).count(),
                    None => rows.len(),
                }
            }
            Tab::Network => update
                .network
                .as_ref()
                .map_or(0, |n| match self.network_panel {
                    NetworkPanel::Interfaces => match query {
                        Some(q) => n
                            .interfaces()
                            .iter()
                            .filter(|i| filter_matches_interface(i, Some(&update.snapshot), q))
                            .count(),
                        None => n.interfaces().len(),
                    },
                    NetworkPanel::Routes => match query {
                        Some(q) => n
                            .routes()
                            .iter()
                            .filter(|r| filter_matches_route(r, q))
                            .count(),
                        None => n.routes().len(),
                    },
                    NetworkPanel::Sockets => match query {
                        Some(q) => n
                            .sockets()
                            .iter()
                            .filter(|s| filter_matches_socket(s, q))
                            .count(),
                        None => n.sockets().len(),
                    },
                }),
            Tab::Ebpf => update.ebpf.as_ref().map_or(0, |e| match query {
                Some(q) => e
                    .events()
                    .iter()
                    .filter(|ev| filter_matches_ebpf(ev, q))
                    .count(),
                None => e.events().len(),
            }),
        })
    }

    /// Adjusts the active panel's scroll position bounded to its matching items.
    fn scroll_by(&mut self, count: isize) {
        let max = self.filtered_item_count().saturating_sub(1);
        let scroll = self.active_scroll_mut();
        *scroll = (*scroll).min(max).saturating_add_signed(count).min(max);
        self.text_scroll = 0;
    }

    /// Scrolls text views (help and details) by one page up or down.
    fn scroll_text_page(&mut self, down: bool) {
        let page = self.text_page_size.max(1);
        self.text_scroll = if down {
            self.text_scroll.saturating_add(page)
        } else {
            self.text_scroll.saturating_sub(page)
        };
    }

    /// Processes a single terminal key event and returns `true` when the UI should quit.
    pub(crate) fn handle_key(&mut self, key: event::KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return false;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
        }
        // Ctrl/Alt chords are not plain keys: Ctrl-Q must not quit and
        // Alt-1 must not switch tabs.
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        if self.too_small {
            // The too-small screen promises only quit; do not open an
            // invisible filter that would swallow the q.
            return matches!(key.code, KeyCode::Char('q') | KeyCode::Esc);
        }
        if self.filtering {
            match key.code {
                KeyCode::Esc => {
                    self.clear_filter();
                }
                KeyCode::Enter => {
                    self.filtering = false;
                    if self.filter.trim().is_empty() {
                        self.filter.clear();
                    }
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.reset_scrolls();
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && self.filter.chars().count() < MAX_FILTER_LEN =>
                {
                    self.filter.push(c);
                    self.reset_scrolls();
                }
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::Char('q') => return true,
            KeyCode::Esc => {
                if self.is_filtered() {
                    self.clear_filter();
                } else {
                    return true;
                }
            }
            KeyCode::Char('/') if !self.help => {
                self.filtering = true;
                self.detail = false;
                self.text_scroll = 0;
            }
            KeyCode::Char('c') if self.is_filtered() => {
                self.clear_filter();
            }
            KeyCode::Char(' ') => {
                self.paused = !self.paused;
                if !self.paused {
                    self.history_cursor = None;
                    if let Some(latest) = self.history.back() {
                        self.update = Some(latest.clone());
                    }
                }
            }
            KeyCode::Char('[') | KeyCode::Char(',') => {
                self.step_history_back();
            }
            KeyCode::Char(']') | KeyCode::Char('.') => {
                self.step_history_forward();
            }
            KeyCode::Char('{') => {
                self.jump_history_oldest();
            }
            KeyCode::Char('}') => {
                self.jump_history_newest();
            }
            KeyCode::Char('?') | KeyCode::Char('h') => {
                self.help = !self.help;
                self.text_scroll = 0;
            }
            KeyCode::Enter => {
                self.detail = !self.detail;
                self.text_scroll = 0;
            }
            KeyCode::Char('s') if self.tab == Tab::Network && !self.help && !self.detail => {
                self.network_panel = self.network_panel.next();
            }
            KeyCode::Char('S') if self.tab == Tab::Network && !self.help && !self.detail => {
                self.network_panel = self.network_panel.prev();
            }
            KeyCode::Tab => {
                self.tab = self.tab.next();
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::BackTab => {
                self.tab = self.tab.prev();
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::Char('1') => {
                self.tab = Tab::Metrics;
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::Char('2') => {
                self.tab = Tab::CpuMemory;
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::Char('3') => {
                self.tab = Tab::Network;
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::Char('4') => {
                self.tab = Tab::Ebpf;
                self.reset_scrolls();
                self.detail = false;
            }
            KeyCode::Left if !self.help && !self.detail => {
                self.tab = self.tab.prev();
                self.reset_scrolls();
            }
            KeyCode::Right if !self.help && !self.detail => {
                self.tab = self.tab.next();
                self.reset_scrolls();
            }
            KeyCode::Down | KeyCode::Char('j') if self.help || self.detail => {
                self.text_scroll = self.text_scroll.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') if self.help || self.detail => {
                self.text_scroll = self.text_scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => self.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll_by(-1),
            KeyCode::Char('n') if !(self.help || (self.detail && self.tab == Tab::CpuMemory)) => {
                self.scroll_by(1);
            }
            KeyCode::Char('p') if !(self.help || (self.detail && self.tab == Tab::CpuMemory)) => {
                self.scroll_by(-1);
            }
            KeyCode::PageDown if self.help || self.detail => self.scroll_text_page(true),
            KeyCode::PageUp if self.help || self.detail => self.scroll_text_page(false),
            KeyCode::PageDown => self.scroll_by(10),
            KeyCode::PageUp => self.scroll_by(-10),
            KeyCode::Home if self.help || self.detail => {
                self.text_scroll = 0;
            }
            KeyCode::Home => {
                *self.active_scroll_mut() = 0;
                self.text_scroll = 0;
            }
            KeyCode::End if self.help || self.detail => {
                self.text_scroll = u16::MAX;
            }
            KeyCode::End => self.scroll_by(isize::MAX),
            _ => {}
        }
        false
    }
}

/// Selects the first title candidate that fits inside `area_width`'s inner border columns.
fn pick_fitting_title(
    area_width: u16,
    candidates: &[&dyn Fn() -> String],
    fallback: &dyn Fn() -> String,
) -> String {
    let max_width = usize::from(area_width.saturating_sub(2));
    for make in candidates {
        let candidate = make();
        if candidate.chars().count() <= max_width {
            return candidate;
        }
    }
    fallback()
}

/// Extracts formatted RX/TX byte-rate strings for a network interface, or `"-"`.
fn interface_rates(name: &str, snapshot: Option<&Snapshot>) -> (String, String) {
    let rx_rate = snapshot
        .and_then(|s| find_metric(s, &format!("network.{name}.rx.bytes_per_second")))
        .map_or_else(|| "-".to_owned(), format_metric_rate);
    let tx_rate = snapshot
        .and_then(|s| find_metric(s, &format!("network.{name}.tx.bytes_per_second")))
        .map_or_else(|| "-".to_owned(), format_metric_rate);
    (rx_rate, tx_rate)
}

/// Draws scrollable wrapped text inside a bordered block.
fn draw_text(frame: &mut Frame<'_>, text: &str, title: &str, scroll: &mut u16, area: Rect) {
    let paragraph = Paragraph::new(text).wrap(Wrap { trim: false });
    let lines = paragraph.line_count(area.width.saturating_sub(2));
    let max_scroll = lines.saturating_sub(area.height.saturating_sub(2) as usize);
    *scroll = usize::from(*scroll).min(max_scroll) as u16;
    frame.render_widget(
        paragraph
            .scroll((*scroll, 0))
            .block(Block::default().title(title).borders(Borders::ALL)),
        area,
    );
}

/// Formats age, collection duration, dropped metrics, and skipped updates for an update sample.
fn format_update_freshness(update: &Update) -> String {
    format!(
        "age {:.1}s | read {:.1}ms | dropped {} | skipped {}",
        update.collected_at.elapsed().as_secs_f64(),
        update.snapshot.collection_duration_ns() as f64 / 1_000_000.0,
        update.snapshot.dropped_metrics(),
        update.skipped_updates
    )
}

/// Formats collector-monotonic time offset (`"-X.Xs"`) between the replayed sample and latest sample.
fn history_replay_delta(view: &View) -> Option<String> {
    view.history_cursor.filter(|&offset| offset > 0)?;
    let latest = view.history.back()?;
    let current = view.update.as_ref()?;
    let delta_ns = latest
        .snapshot
        .monotonic_ns()
        .checked_sub(current.snapshot.monotonic_ns())?;
    Some(format!("-{:.1}s", delta_ns as f64 / 1_000_000_000.0))
}

/// Renders the complete terminal dashboard into the given frame.
pub fn draw(frame: &mut Frame<'_>, view: &mut View) {
    let area = frame.area();
    let mode = if view.fixture {
        "fixture"
    } else {
        view.update
            .as_ref()
            .map_or("live", |update| mode_name(update.snapshot.mode()))
    };
    view.too_small = area.width < 35 || area.height < 10;
    if view.too_small {
        let message = format!("LiDB {mode}\nTerminal too small\nResize to 35x10; q quits");
        frame.render_widget(Paragraph::new(message), area);
        return;
    }
    let layout = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(area);
    view.text_page_size = layout[1].height.saturating_sub(2).max(1);
    let state = match view.history_cursor {
        Some(offset) => format!("PAUSED [-{offset}/{}]", view.history.len()),
        None if view.paused => "PAUSED".to_owned(),
        None => "running".to_owned(),
    };
    let delta = history_replay_delta(view);
    let freshness = match (delta, view.update.as_ref()) {
        (Some(dt), Some(update)) => format!("dt {dt} | {}", format_update_freshness(update)),
        (None, Some(update)) => format_update_freshness(update),
        (_, None) if view.history_cursor.is_some() => "history empty".to_owned(),
        (_, None) => "awaiting first sample".to_owned(),
    };
    let filter_label = view.filter_display();
    let header_title = match filter_label {
        Some(q) => pick_fitting_title(
            layout[0].width,
            &[
                &|| format!(" LiDB {mode} | filter: \"{q}\" | read-only host metrics "),
                &|| format!(" LiDB {mode} | filter: \"{q}\" "),
            ],
            &|| format!(" LiDB {mode} [filter] "),
        ),
        None => pick_fitting_title(
            layout[0].width,
            &[&|| format!(" LiDB {mode} | read-only host metrics ")],
            &|| format!(" LiDB {mode} "),
        ),
    };
    let header_block = Block::default().title(header_title).borders(Borders::ALL);
    let inner_header = header_block.inner(layout[0]);
    frame.render_widget(header_block, layout[0]);

    if inner_header.width >= 78 {
        let header_layout =
            Layout::horizontal([Constraint::Min(24), Constraint::Length(51)]).split(inner_header);
        frame.render_widget(
            Paragraph::new(format!("{state} | {freshness}")),
            header_layout[0],
        );
        let tabs = Tabs::new(Tab::ALL.iter().map(|tab| tab.label()).collect::<Vec<_>>())
            .select(view.tab as usize)
            .highlight_style(Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED));
        frame.render_widget(tabs, header_layout[1]);
    } else {
        let badge = view.tab.compact_badge();
        if inner_header.width >= 52 {
            let badge_width = u16::try_from(badge.chars().count()).unwrap_or(u16::MAX);
            let header_layout = Layout::horizontal([
                Constraint::Fill(1),
                Constraint::Length(1),
                Constraint::Length(badge_width),
            ])
            .split(inner_header);
            frame.render_widget(
                Paragraph::new(format!("{state} | {freshness}")),
                header_layout[0],
            );
            frame.render_widget(
                Paragraph::new(badge)
                    .style(Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)),
                header_layout[2],
            );
        } else {
            frame.render_widget(
                Paragraph::new(format!("{badge} {state} | {freshness}")),
                inner_header,
            );
        }
    }
    if view.filtering {
        let prompt = format!(
            "/{}█  [Enter: apply | Esc: cancel | Backspace: erase]",
            view.filter
        );
        frame.render_widget(
            Paragraph::new(prompt).style(Style::default().add_modifier(Modifier::BOLD)),
            layout[2],
        );
    } else if let Some(q) = filter_label {
        let shortcuts = if view.help {
            format!("[Filter: \"{q}\" (c to clear)] | q quit | Up/Dn / PgUp/PgDn scroll text")
        } else if view.detail {
            if view.tab == Tab::CpuMemory {
                format!(
                    "[Filter: \"{q}\" (c to clear)] | q quit | Up/Dn / PgUp/PgDn scroll text | Enter returns"
                )
            } else {
                format!(
                    "[Filter: \"{q}\" (c to clear)] | q quit | Up/Dn / PgUp/PgDn scroll text | n/p item"
                )
            }
        } else if view.tab == Tab::Network {
            format!(
                "[Filter: \"{q}\" (c to clear)] | q quit | / search | s focus ({}) | Tab / 1-4 tab | ? help | Up/Down scroll",
                view.network_panel.label()
            )
        } else {
            format!(
                "[Filter: \"{q}\" (c to clear)] | q quit | / search | Tab / 1-4 tab | ? help | Enter detail | Up/Down scroll"
            )
        };
        frame.render_widget(Paragraph::new(shortcuts), layout[2]);
    } else {
        let shortcuts = if view.help {
            "q quit | Up/Dn / PgUp/PgDn scroll text".to_owned()
        } else if view.detail {
            if view.tab == Tab::CpuMemory {
                "q quit | Up/Dn / PgUp/PgDn scroll text | Enter returns".to_owned()
            } else {
                "q quit | Up/Dn / PgUp/PgDn scroll text | n/p item".to_owned()
            }
        } else if view.tab == Tab::Network {
            format!(
                "q quit | / search | s focus ({}) | Tab / 1-4 tab | Space pause | [ ] {{ }} history | ? help | Up/Down scroll",
                view.network_panel.label()
            )
        } else {
            "q quit | / search | Tab / 1-4 tab | Space pause | [ ] { } history | ? help | Enter detail | Up/Down scroll".to_owned()
        };
        frame.render_widget(Paragraph::new(shortcuts), layout[2]);
    }
    if view.help {
        const HELP_TEXT: &str = "q, Esc, Ctrl-C: quit\nTab, 1, 2, 3, 4, Left/Right: switch between 1:Metrics, 2:CPU/Mem, 3:Network, and 4:eBPF tabs\ns, S: cycle active Network section (Interfaces / Routes / Sockets) for scrolling and Enter detail inspection on Tab 3\n/: interactive substring search filter across Metrics, Disk I/O, Network (interfaces/routes/sockets), and eBPF events\nc: clear active search filter (or Esc when not in search input mode)\nSpace: pause displayed snapshot (sampling continues)\n[, ], {, }: step backward/forward or jump to oldest/newest sample in history (auto-pauses; Space resumes live)\n?, h: toggle help\nEnter: toggle full details for active item (or confirm search query in filter mode)\nUp/Down, j/k: scroll items (scroll text in help/details)\nn, p: next/previous item (works in table and detail views)\nPageUp/PageDown: scroll ten items or one page of text\nHome/End: first/last item or start/end of text\n\nSearch queries match case-insensitively across metric names, sources, units, block devices, interfaces, routes, endpoints, family, and states.\nAge is time since collection; paused values grow older.\nUnavailable states retain their reason; no missing value becomes zero.\nSkipped counts snapshots replaced before the UI consumed them.\nDropped counts metrics omitted by the collector.\nRates require two valid counter samples.\nAll timestamps use this collector's monotonic clock.\nFixture readings are test input, not live host measurements.";
        let help_body = if area.width >= 96 {
            format!("{}\n\n{}", crate::config::ASCII_LOGO, HELP_TEXT)
        } else {
            HELP_TEXT.to_string()
        };
        draw_text(
            frame,
            &help_body,
            " Help ",
            &mut view.text_scroll,
            layout[1],
        );
        return;
    }
    let Some(update) = &view.update else {
        frame.render_widget(
            Paragraph::new("Reading local procfs; rates await the next sample."),
            layout[1],
        );
        return;
    };
    let metrics = update.snapshot.metrics();
    let filtered_metrics = view.filtered_metrics(metrics);
    let total_metrics = metrics.len();
    let matched_metrics = filtered_metrics.len();
    let start = clamp_scroll(view.scroll, matched_metrics);
    if view.detail {
        let (text, title) = match view.tab {
            Tab::Metrics => {
                let text = filtered_metrics.get(start).map_or_else(
                    || match filter_label {
                        Some(q) => format!("No metrics match filter \"{q}\""),
                        None => "No metrics collected".into(),
                    },
                    |metric| {
                        format!(
                            "{}\n{}\nunit: {}\nsource: {}\nobservation: {}ns (collector monotonic)",
                            metric.name(),
                            value_text(metric),
                            metric.unit().as_str(),
                            metric.source(),
                            metric.monotonic_ns()
                        )
                    },
                );
                let title = match filter_label {
                    Some(q) => format!(" Metric detail [Filter: \"{q}\"] | Enter returns "),
                    None => " Metric detail | Enter returns ".to_string(),
                };
                (text, title)
            }
            Tab::Network => {
                let heading = view.network_panel.detail_heading();
                let title = match filter_label {
                    Some(q) => format!(" {heading} [Filter: \"{q}\"] | Enter returns "),
                    None => format!(" {heading} | Enter returns "),
                };
                (
                    format_network_detail(
                        update.network.as_ref(),
                        &update.snapshot,
                        view.network_panel,
                        view.active_scroll(),
                        filter_label,
                    ),
                    title,
                )
            }
            Tab::Ebpf => {
                let events = update.ebpf.as_ref().map(|e| e.events()).unwrap_or(&[]);
                let filtered_events = view.filtered_ebpf_events(events);
                let ebpf_start = clamp_scroll(view.scroll, filtered_events.len());
                let text = filtered_events.get(ebpf_start).map_or_else(
                    || match filter_label {
                        Some(q) => format!("No eBPF events match filter \"{q}\""),
                        None => "No eBPF events observed".into(),
                    },
                    |event| {
                        let transition = format_ebpf_transition(event);
                        let src = crate::output::format_socket_endpoint(
                            event.local_address(),
                            event.local_port(),
                        );
                        let dst = crate::output::format_socket_endpoint(
                            event.remote_address(),
                            event.remote_port(),
                        );
                        let rtt = event.round_trip_us().map_or("-".to_string(), |us| {
                            format!("{:.1}ms ({us} µs)", us as f64 / 1000.0)
                        });
                        format!(
                            "Event: {}\nProcess: {} [PID {}]\nAddress Family: {}\nSource Endpoint: {src}\nDestination Endpoint: {dst}\nState Transition: {transition}\nRound-Trip Latency: {rtt}\nTracepoint: sock:inet_sock_set_state\nTimestamp: {}ns (collector monotonic)",
                            event.event_type().as_str(),
                            event.comm(),
                            event.pid(),
                            event.family().as_str(),
                            event.timestamp_ns()
                        )
                    },
                );
                let title = match filter_label {
                    Some(q) => format!(" eBPF Event detail [Filter: \"{q}\"] | Enter returns "),
                    None => " eBPF Event detail | Enter returns ".to_string(),
                };
                (text, title)
            }
            Tab::CpuMemory => {
                let text = format_cpu_memory_detail(&update.snapshot, filter_label);
                let title = match filter_label {
                    Some(q) => format!(" CPU & Memory detail [Filter: \"{q}\"] | Enter returns "),
                    None => " CPU & Memory detail | Enter returns ".to_string(),
                };
                (text, title)
            }
        };
        draw_text(frame, &text, &title, &mut view.text_scroll, layout[1]);
        return;
    }
    if view.tab == Tab::CpuMemory {
        draw_cpu_mem(
            frame,
            &update.snapshot,
            view.scroll,
            filter_label,
            layout[1],
        );
        return;
    }
    if view.tab == Tab::Network {
        draw_network(
            frame,
            update.network.as_ref(),
            Some(&update.snapshot),
            view.network_panel,
            view.iface_scroll,
            view.route_scroll,
            view.scroll,
            filter_label,
            layout[1],
        );
        return;
    }
    if view.tab == Tab::Ebpf {
        draw_ebpf(
            frame,
            update.ebpf.as_ref(),
            view.scroll,
            filter_label,
            layout[1],
        );
        return;
    }
    if total_metrics > 0 && matched_metrics == 0 {
        if let Some(q) = filter_label {
            let mono = update.snapshot.monotonic_ns();
            let title = pick_fitting_title(
                layout[1].width,
                &[&|| format!(" Metrics (0 of {total_metrics}) [Filter: \"{q}\"] | {mono}ns ")],
                &|| format!(" Metrics (0/{total_metrics}) "),
            );
            frame.render_widget(
                Paragraph::new(format!(
                    "No metrics match filter \"{q}\" ({total_metrics} total metrics)."
                ))
                .wrap(Wrap { trim: true })
                .block(Block::default().title(title).borders(Borders::ALL)),
                layout[1],
            );
            return;
        }
    }
    let metrics_data_cap = layout[1].height.saturating_sub(3).max(1) as usize;
    let metrics_end = start.saturating_add(metrics_data_cap).min(matched_metrics);
    if area.width >= 90 {
        let rows = filtered_metrics.iter().skip(start).map(|metric| {
            Row::new(vec![
                metric.name().to_owned(),
                value_text(metric),
                metric.unit().as_str().to_owned(),
                metric.source().to_owned(),
            ])
        });
        let mono = update.snapshot.monotonic_ns();
        let title = match filter_label {
            Some(q) => pick_fitting_title(
                layout[1].width,
                &[
                    &|| {
                        format!(
                            " Metrics {}..{} of {matched_metrics} [Filter: \"{q}\" ({matched_metrics}/{total_metrics} matched)] | {mono}ns ",
                            start.saturating_add(1),
                            metrics_end
                        )
                    },
                    &|| format!(" Metrics ({matched_metrics}/{total_metrics}) [Filter: \"{q}\"] "),
                ],
                &|| format!(" Metrics ({matched_metrics}/{total_metrics}) "),
            ),
            None => {
                let shown_start = if total_metrics == 0 {
                    0
                } else {
                    start.saturating_add(1)
                };
                let visible = metrics_end.saturating_sub(start);
                pick_fitting_title(
                    layout[1].width,
                    &[
                        &|| {
                            format!(
                                " Metrics {shown_start}..{metrics_end} of {total_metrics} | {mono}ns "
                            )
                        },
                        &|| format!(" Metrics {shown_start}..{metrics_end} of {total_metrics} "),
                    ],
                    &|| format!(" Metrics ({visible}/{total_metrics}) "),
                )
            }
        };
        let table = Table::new(
            rows,
            [
                Constraint::Percentage(30),
                Constraint::Percentage(30),
                Constraint::Percentage(18),
                Constraint::Percentage(22),
            ],
        )
        .header(
            Row::new(["Metric", "Value / state", "Unit", "Source"])
                .style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .block(Block::default().title(title).borders(Borders::ALL));
        frame.render_widget(table, layout[1]);
    } else {
        let mut lines = Vec::new();
        for metric in filtered_metrics
            .iter()
            .skip(start)
            .take(layout[1].height as usize)
        {
            lines.push(
                Line::from(metric.name().to_owned())
                    .style(Style::default().add_modifier(Modifier::BOLD)),
            );
            lines.push(Line::from(format!(
                "{} {}",
                value_text(metric),
                metric.unit().as_str()
            )));
            lines.push(Line::from(format!("source: {}", metric.source())));
        }
        let mono = update.snapshot.monotonic_ns();
        let title = match filter_label {
            Some(q) => pick_fitting_title(
                layout[1].width,
                &[
                    &|| {
                        format!(
                            " Metrics [Filter: \"{q}\" ({matched_metrics}/{total_metrics})] | {mono}ns "
                        )
                    },
                    &|| format!(" Metrics ({matched_metrics}/{total_metrics}) [Filter: \"{q}\"] "),
                ],
                &|| format!(" Metrics ({matched_metrics}/{total_metrics}) "),
            ),
            None => pick_fitting_title(
                layout[1].width,
                &[&|| format!(" Metrics | {mono}ns "), &|| {
                    format!(" Metrics ({total_metrics}) ")
                }],
                &|| " Metrics ".to_owned(),
            ),
        };
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(Block::default().title(title).borders(Borders::ALL)),
            layout[1],
        );
    }
}

/// Finds a metric observation within a snapshot by its exact unique name.
fn find_metric<'a>(
    snapshot: &'a Snapshot,
    name: &str,
) -> Option<&'a MetricObservation<MetricValue>> {
    snapshot.metrics().iter().find(|m| m.name() == name)
}

/// Formats a metric observation for display, or returns "not probed" if absent.
fn metric_display(m: Option<&MetricObservation<MetricValue>>) -> String {
    m.map_or_else(|| "not probed".to_owned(), value_text)
}

/// Formats a non-negative finite byte quantity or rate with binary (1024) scaling.
fn format_binary_scaled(value: f64, units: &[&str; 5]) -> String {
    if !value.is_finite() || value < 0.0 {
        return "-".to_owned();
    }
    let mut scaled = if value == 0.0 { 0.0 } else { value };
    let mut unit = 0;
    while scaled >= 1024.0 && unit < 4 {
        scaled /= 1024.0;
        unit += 1;
    }
    // Rounding can reach 1024.0 just below the next unit; promote instead
    // of printing "1024.0 KB/s".
    if unit > 0 && unit < 4 && format!("{scaled:.1}") == "1024.0" {
        scaled /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{scaled:.0} {}", units[0])
    } else {
        format!("{scaled:.1} {}", units[unit])
    }
}

/// Formats a byte rate (bytes per second) into a human-readable throughput string.
fn format_rate_value(value: f64) -> String {
    format_binary_scaled(value, &["B/s", "KB/s", "MB/s", "GB/s", "TB/s"])
}

/// Formats a cumulative byte count into a human-readable IEC quantity string.
fn format_bytes_value(value: f64) -> String {
    format_binary_scaled(value, &["B", "KiB", "MiB", "GiB", "TiB"])
}

/// Returns the available numeric value of a metric observation, if present.
fn metric_as_f64(metric: &MetricObservation<MetricValue>) -> Option<f64> {
    match metric.state().available_value() {
        Some(MetricValue::Number(num)) => Some(*num),
        Some(MetricValue::Integer(int)) => Some(*int as f64),
        None => None,
    }
}

/// Extracts and formats a metric value as a transfer rate if available.
fn format_metric_rate(metric: &MetricObservation<MetricValue>) -> String {
    metric_as_f64(metric).map_or_else(|| "-".to_owned(), format_rate_value)
}

/// Extracts and formats a metric value as a binary byte total if available.
fn format_metric_bytes(metric: &MetricObservation<MetricValue>) -> String {
    metric_as_f64(metric).map_or_else(|| "-".to_owned(), format_bytes_value)
}

/// Formats optional interface link speed (Mbps) into a compact table cell (`"-"` when unavailable).
fn format_interface_speed(speed_mbps: Option<u64>) -> String {
    match speed_mbps {
        None => "-".to_owned(),
        Some(speed) if speed >= 1000 && speed % 1000 == 0 => {
            format!("{}G", speed / 1000)
        }
        Some(speed) if speed >= 1000 && speed % 100 == 0 => {
            format!("{}.{}G", speed / 1000, (speed % 1000) / 100)
        }
        Some(speed) => format!("{speed}M"),
    }
}

/// Returns the available unsigned integer value of a metric observation, if present.
fn metric_as_u64(metric: &MetricObservation<MetricValue>) -> Option<u64> {
    match metric.state().available_value() {
        Some(MetricValue::Integer(int)) => Some(*int),
        Some(MetricValue::Number(_)) | None => None,
    }
}

/// Summarizes an RX/TX integer counter pair without fabricating missing counters as zero (`Rule R04`).
/// Returns `(cell, has_nonzero)` where `cell` is `"-"` when neither side confirms a total.
fn summarize_interface_counter_pair(
    snapshot: &Snapshot,
    rx_name: &str,
    tx_name: &str,
) -> (String, bool) {
    match (
        find_metric(snapshot, rx_name).and_then(metric_as_u64),
        find_metric(snapshot, tx_name).and_then(metric_as_u64),
    ) {
        (Some(a), Some(b)) => {
            let total = a.saturating_add(b);
            (total.to_string(), total > 0)
        }
        (Some(v), None) | (None, Some(v)) if v > 0 => (format!("{v}+"), true),
        _ => ("-".to_owned(), false),
    }
}

/// Formats combined RX+TX error/drop counts for an interface and flags non-zero values.
/// Returns `"-"` when neither error nor drop counters are available (`Rule R04`).
fn interface_error_drop_summary(name: &str, snapshot: Option<&Snapshot>) -> (String, bool) {
    let Some(snap) = snapshot else {
        return ("-".to_owned(), false);
    };
    let rx_err = format!("network.{name}.rx.errors");
    let tx_err = format!("network.{name}.tx.errors");
    let rx_drop = format!("network.{name}.rx.drops");
    let tx_drop = format!("network.{name}.tx.drops");
    let (err_cell, err_nonzero) = summarize_interface_counter_pair(snap, &rx_err, &tx_err);
    let (drop_cell, drop_nonzero) = summarize_interface_counter_pair(snap, &rx_drop, &tx_drop);
    let cell = if err_cell == "-" && drop_cell == "-" {
        "-".to_owned()
    } else {
        format!("{err_cell}/{drop_cell}")
    };
    (cell, err_nonzero || drop_nonzero)
}

/// Grouped `/proc/diskstats` observations for a single block device.
#[derive(Clone, Copy, Default)]
struct DiskIoRow<'a> {
    device: &'a str,
    read_rate: Option<&'a MetricObservation<MetricValue>>,
    write_rate: Option<&'a MetricObservation<MetricValue>>,
    read_bytes: Option<&'a MetricObservation<MetricValue>>,
    write_bytes: Option<&'a MetricObservation<MetricValue>>,
}

/// Collects per-device Disk I/O metric groups sorted deterministically by device name.
fn collect_disk_io_rows(snapshot: &Snapshot) -> Vec<DiskIoRow<'_>> {
    enum DiskField {
        ReadRate,
        WriteRate,
        ReadBytes,
        WriteBytes,
    }

    const SUFFIXES: [(&str, DiskField); 4] = [
        (".read.bytes_per_second", DiskField::ReadRate),
        (".write.bytes_per_second", DiskField::WriteRate),
        (".read.bytes", DiskField::ReadBytes),
        (".write.bytes", DiskField::WriteBytes),
    ];

    let mut rows = BTreeMap::<&str, DiskIoRow<'_>>::new();
    for metric in snapshot.metrics() {
        let Some(rest) = metric.name().strip_prefix("disk.") else {
            continue;
        };
        for (suffix, field) in &SUFFIXES {
            if let Some(dev) = rest.strip_suffix(suffix).filter(|d| !d.is_empty()) {
                let row = rows.entry(dev).or_insert_with(|| DiskIoRow {
                    device: dev,
                    ..DiskIoRow::default()
                });
                match field {
                    DiskField::ReadRate => row.read_rate = Some(metric),
                    DiskField::WriteRate => row.write_rate = Some(metric),
                    DiskField::ReadBytes => row.read_bytes = Some(metric),
                    DiskField::WriteBytes => row.write_bytes = Some(metric),
                }
                break;
            }
        }
    }
    rows.into_values().collect()
}

/// Formats a rate metric for detail view, preserving typed unavailability reasons.
fn format_disk_rate_detail(metric: Option<&MetricObservation<MetricValue>>) -> String {
    match metric {
        Some(obs) if obs.state().available_value().is_some() => format_metric_rate(obs),
        Some(obs) => value_text(obs),
        None => "not probed".to_owned(),
    }
}

/// Formats a byte counter metric for detail view, preserving exact bytes and typed reasons.
fn format_disk_bytes_detail(metric: Option<&MetricObservation<MetricValue>>) -> String {
    match metric {
        Some(obs) if obs.state().available_value().is_some() => {
            format!("{} ({} B)", format_metric_bytes(obs), value_text(obs))
        }
        Some(obs) => value_text(obs),
        None => "not probed".to_owned(),
    }
}

/// Formats uptime in seconds into a human-friendly duration string (e.g. "2d 4h 12m 30s (187950s)").
fn format_uptime_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "-".to_owned();
    }
    let total_secs = seconds as u64;
    let days = total_secs / 86400;
    let hours = (total_secs % 86400) / 3600;
    let minutes = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m {secs}s ({seconds:.0}s)")
    } else if hours > 0 {
        format!("{hours}h {minutes}m {secs}s ({seconds:.0}s)")
    } else if minutes > 0 {
        format!("{minutes}m {secs}s ({seconds:.0}s)")
    } else {
        format!("{seconds:.1}s")
    }
}

/// Formats a comprehensive deep-dive system resource summary for the CPU and Memory tab.
fn format_cpu_memory_detail(snapshot: &Snapshot, filter_query: Option<&str>) -> String {
    let cpu_busy = metric_display(find_metric(snapshot, "cpu.busy.percent"));
    let user = metric_display(find_metric(snapshot, "cpu.user.ticks"));
    let system = metric_display(find_metric(snapshot, "cpu.system.ticks"));
    let idle = metric_display(find_metric(snapshot, "cpu.idle.ticks"));
    let iowait = metric_display(find_metric(snapshot, "cpu.iowait.ticks"));
    let steal = metric_display(find_metric(snapshot, "cpu.steal.ticks"));
    let nice = metric_display(find_metric(snapshot, "cpu.nice.ticks"));
    let irq = metric_display(find_metric(snapshot, "cpu.irq.ticks"));
    let softirq = metric_display(find_metric(snapshot, "cpu.softirq.ticks"));

    let mem_total = find_metric(snapshot, "memory.total.bytes");
    let mem_used = find_metric(snapshot, "memory.used.bytes");
    let mem_avail = find_metric(snapshot, "memory.available.bytes");

    let mem_summary = match (
        mem_total.map(MetricObservation::state),
        mem_used.map(MetricObservation::state),
    ) {
        (Some(MetricState::Available(total_val)), Some(MetricState::Available(used_val))) => {
            let total = total_val.as_f64();
            let used = used_val.as_f64();
            let total_gib = total / 1_073_741_824.0;
            let used_gib = used / 1_073_741_824.0;
            let pct = if total > 0.0 {
                ((used / total) * 100.0).clamp(0.0, 100.0) as u16
            } else {
                0
            };
            let avail_str = match mem_avail.map(MetricObservation::state) {
                Some(MetricState::Available(avail_val)) => {
                    format!("{:.2} GiB", avail_val.as_f64() / 1_073_741_824.0)
                }
                _ => "n/a".to_owned(),
            };
            format!(
                "Total: {total_gib:.2} GiB ({total:.0} B)\nUsed: {used_gib:.2} GiB ({used:.0} B) [{pct}%]\nAvailable: {avail_str}"
            )
        }
        _ => {
            let total_str = mem_total.map_or_else(|| "not probed".to_owned(), value_text);
            let used_str = mem_used.map_or_else(|| "not probed".to_owned(), value_text);
            format!("Total: {total_str}\nUsed: {used_str}")
        }
    };

    let swap_total = find_metric(snapshot, "swap.total.bytes");
    let swap_used = find_metric(snapshot, "swap.used.bytes");

    let swap_summary = match (
        swap_total.map(MetricObservation::state),
        swap_used.map(MetricObservation::state),
    ) {
        (Some(MetricState::Available(total_val)), Some(MetricState::Available(used_val))) => {
            let total = total_val.as_f64();
            let used = used_val.as_f64();
            if total > 0.0 {
                let total_gib = total / 1_073_741_824.0;
                let used_gib = used / 1_073_741_824.0;
                let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as u16;
                format!(
                    "Total: {total_gib:.2} GiB ({total:.0} B)\nUsed: {used_gib:.2} GiB ({used:.0} B) [{pct}%]"
                )
            } else {
                "No swap configured (0 B)".to_owned()
            }
        }
        _ => {
            let total_str = swap_total.map_or_else(|| "not probed".to_owned(), value_text);
            let used_str = swap_used.map_or_else(|| "not probed".to_owned(), value_text);
            format!("Total: {total_str}\nUsed: {used_str}")
        }
    };

    let psi_cpu = metric_display(find_metric(snapshot, "pressure.cpu.some.avg10.percent"));
    let psi_mem = metric_display(find_metric(snapshot, "pressure.memory.some.avg10.percent"));
    let psi_io = metric_display(find_metric(snapshot, "pressure.io.some.avg10.percent"));

    let load1 = metric_display(find_metric(snapshot, "load.1m"));
    let load5 = metric_display(find_metric(snapshot, "load.5m"));
    let load15 = metric_display(find_metric(snapshot, "load.15m"));

    let uptime =
        match find_metric(snapshot, "uptime.seconds").and_then(|m| m.state().available_value()) {
            Some(MetricValue::Number(s)) => format_uptime_duration(*s),
            Some(MetricValue::Integer(s)) => format_uptime_duration(*s as f64),
            _ => metric_display(find_metric(snapshot, "uptime.seconds")),
        };

    let net_devs = metric_display(find_metric(snapshot, "network.state"));
    let disk_devs = metric_display(find_metric(snapshot, "disk.state"));
    let disk_rows = collect_disk_io_rows(snapshot);
    let filtered_disks = filter_disk_io_rows(&disk_rows, filter_query);
    let disk_section = if disk_rows.is_empty() {
        format!(
            "\n\n--- Block Devices / Disk I/O (/proc/diskstats) ---\n{}",
            format_disk_io_unavailable_message(snapshot)
        )
    } else {
        let disk_source_status = match find_metric(snapshot, "disk.state") {
            Some(obs) => match obs.state().available_value() {
                Some(MetricValue::Integer(n)) => {
                    let noun = device_noun(usize::try_from(*n).unwrap_or(2));
                    format!("available ({n} {noun})")
                }
                Some(MetricValue::Number(n)) => format!("available ({n} devices)"),
                None => value_text(obs),
            },
            None => "not probed".to_owned(),
        };
        let header = match filter_query {
            Some(q) => format!(
                "\n\n--- Block Devices / Disk I/O [{}/{} matching \"{q}\"] (/proc/diskstats) ---\nSource Status: {disk_source_status}",
                filtered_disks.len(),
                disk_rows.len()
            ),
            None => format!(
                "\n\n--- Block Devices / Disk I/O (/proc/diskstats) ---\nSource Status: {disk_source_status}"
            ),
        };
        let mut section = header;
        if filtered_disks.is_empty() {
            if let Some(q) = filter_query {
                let total = disk_rows.len();
                let noun = device_noun(total);
                let _ = write!(
                    section,
                    "\nNo block devices match filter \"{q}\" ({total} total {noun})"
                );
            }
        } else {
            for row in &filtered_disks {
                let read_rate = format_disk_rate_detail(row.read_rate);
                let write_rate = format_disk_rate_detail(row.write_rate);
                let read_total = format_disk_bytes_detail(row.read_bytes);
                let write_total = format_disk_bytes_detail(row.write_bytes);
                let _ = write!(
                    section,
                    "\n\nDevice: {}\nRead Rate: {read_rate} (total: {read_total})\nWrite Rate: {write_rate} (total: {write_total})",
                    row.device
                );
            }
        }
        section
    };

    format!(
        "--- CPU Subsystem (/proc/stat) ---\n\
         CPU Busy: {cpu_busy}\n\
         Ticks: user {user} | sys {system} | idle {idle}\n\
         Wait: iowait {iowait} | steal {steal} | nice {nice}\n\
         Interrupts: irq {irq} | softirq {softirq}\n\
         PSI CPU Stall (avg10): {psi_cpu}\n\n\
         --- Memory Subsystem (/proc/meminfo) ---\n\
         {mem_summary}\n\
         PSI Memory Stall (avg10): {psi_mem}\n\n\
         --- Swap Space (/proc/meminfo) ---\n\
         {swap_summary}\n\n\
         --- System Activity & Pressure (/proc/loadavg & /proc/uptime) ---\n\
         Load Average: 1m: {load1} | 5m: {load5} | 15m: {load15}\n\
         System Uptime: {uptime}\n\
         PSI I/O Stall (avg10): {psi_io}\n\
         Active Network Devices: {net_devs}\n\
         Active Disk Devices: {disk_devs}\n\
         Collector Monotonic: {}ns{disk_section}",
        snapshot.monotonic_ns()
    )
}

/// Appends complete interface link, rate, byte, error, and drop telemetry lines.
fn write_interface_summary(detail: &mut String, iface: &InterfaceRecord, snapshot: &Snapshot) {
    let name = iface.name();
    let (rx_rate, tx_rate) = interface_rates(name, Some(snapshot));
    let rx_bytes = find_metric(snapshot, &format!("network.{name}.rx.bytes"))
        .map_or_else(|| "-".to_owned(), value_text);
    let tx_bytes = find_metric(snapshot, &format!("network.{name}.tx.bytes"))
        .map_or_else(|| "-".to_owned(), value_text);
    let rx_err = find_metric(snapshot, &format!("network.{name}.rx.errors"))
        .map_or_else(|| "-".to_owned(), value_text);
    let tx_err = find_metric(snapshot, &format!("network.{name}.tx.errors"))
        .map_or_else(|| "-".to_owned(), value_text);
    let rx_drop = find_metric(snapshot, &format!("network.{name}.rx.drops"))
        .map_or_else(|| "-".to_owned(), value_text);
    let tx_drop = find_metric(snapshot, &format!("network.{name}.tx.drops"))
        .map_or_else(|| "-".to_owned(), value_text);
    let mtu = iface.mtu().map_or("-".into(), |m| m.to_string());
    let mac = iface.mac_address().map_or("-".into(), |m| m.to_string());
    let speed = iface
        .speed_mbps()
        .map_or("-".into(), |s| format!("{s} Mbps"));
    let flags = if iface.flags().is_empty() {
        "-".to_string()
    } else {
        format!("<{}>", iface.flags().join(","))
    };
    let _ = write!(
        detail,
        "Interface: {}: state {}\nState: {}\nMTU: {}\nMAC: {}\nSpeed: {}\nFlags: {}\nRX Rate: {} (total: {} B, err: {}, drop: {})\nTX Rate: {} (total: {} B, err: {}, drop: {})",
        name,
        iface.oper_state().as_str(),
        iface.oper_state().as_str(),
        mtu,
        mac,
        speed,
        flags,
        rx_rate,
        rx_bytes,
        rx_err,
        rx_drop,
        tx_rate,
        tx_bytes,
        tx_err,
        tx_drop,
    );
}

/// Formats a comprehensive deep-dive network subsystem summary for the Network tab.
fn format_network_detail(
    report: Option<&lidb_core::network::NetworkReport>,
    snapshot: &Snapshot,
    network_panel: NetworkPanel,
    selected_idx: usize,
    filter_query: Option<&str>,
) -> String {
    let Some(report) = report else {
        return "Reading local procfs network tables; awaiting next sample.".into();
    };

    let sockets = report.sockets();
    let ifaces = report.interfaces();
    let routes = report.routes();

    let mut detail = String::new();

    let ns_desc = match report.namespace() {
        Some(ns) => match ns.inode() {
            Some(ino) => format!("{} (inode: {ino})", ns.name()),
            None => ns.name().to_string(),
        },
        None => "default / not identified".to_owned(),
    };

    let filtered_sockets: Vec<&SocketRecord> = match filter_query {
        Some(q) => sockets
            .iter()
            .filter(|s| filter_matches_socket(s, q))
            .collect(),
        None => sockets.iter().collect(),
    };
    let filtered_ifaces: Vec<&InterfaceRecord> = match filter_query {
        Some(q) => ifaces
            .iter()
            .filter(|iface| filter_matches_interface(iface, Some(snapshot), q))
            .collect(),
        None => ifaces.iter().collect(),
    };
    let filtered_routes: Vec<&RouteRecord> = match filter_query {
        Some(q) => routes
            .iter()
            .filter(|route| filter_matches_route(route, q))
            .collect(),
        None => routes.iter().collect(),
    };
    let filter_tag = match filter_query {
        Some(q) => format!(" [Filter: \"{q}\"]"),
        None => String::new(),
    };

    // Section 1: Selected Item Inspection aligned with active NetworkPanel focus
    match network_panel {
        NetworkPanel::Interfaces => {
            let iface_start = clamp_scroll(selected_idx, filtered_ifaces.len());
            if let Some(iface) = filtered_ifaces.get(iface_start) {
                let _ = writeln!(
                    detail,
                    "--- Selected Interface [{}/{}]{filter_tag} ---",
                    iface_start + 1,
                    filtered_ifaces.len(),
                );
                write_interface_summary(&mut detail, iface, snapshot);
                let _ = write!(detail, "\nNetwork Namespace: {ns_desc}");
            } else if let Some(q) = filter_query.filter(|_| !ifaces.is_empty()) {
                let _ = write!(
                    detail,
                    "--- Selected Interface ---\nNo network interfaces match filter \"{q}\" ({} total interfaces)",
                    ifaces.len()
                );
            } else if sockets.is_empty() && routes.is_empty() {
                detail.push_str("No network sockets or interfaces collected");
            } else {
                detail.push_str("--- Selected Interface ---\nNo network interfaces collected");
            }
        }
        NetworkPanel::Routes => {
            let route_start = clamp_scroll(selected_idx, filtered_routes.len());
            if let Some(route) = filtered_routes.get(route_start) {
                let dst = format!("{}/{}", route.destination(), route.prefix_len());
                let gw = route
                    .gateway()
                    .map_or("direct / on-link".into(), |g| g.to_string());
                let metric = route.metric().map_or("-".into(), |m| m.to_string());
                let src = match (route.source_prefix(), route.source_prefix_len()) {
                    (Some(ip), Some(len)) => format!("{ip}/{len}"),
                    _ => "-".to_owned(),
                };
                let _ = write!(
                    detail,
                    "--- Selected Route [{}/{}]{filter_tag} ---\nDestination: {}\nGateway: {}\nInterface: {}\nMetric: {}\nSource Prefix: {}\nAddress Family: {}\nNetwork Namespace: {}",
                    route_start + 1,
                    filtered_routes.len(),
                    dst,
                    gw,
                    route.interface(),
                    metric,
                    src,
                    route.family().as_str(),
                    ns_desc,
                );
            } else if let Some(q) = filter_query.filter(|_| !routes.is_empty()) {
                let _ = write!(
                    detail,
                    "--- Selected Route ---\nNo routes match filter \"{q}\" ({} total routes)",
                    routes.len()
                );
            } else if ifaces.is_empty() && sockets.is_empty() {
                detail.push_str("No network sockets or interfaces collected");
            } else {
                detail.push_str("--- Selected Route ---\nNo routes observed");
            }
        }
        NetworkPanel::Sockets => {
            let sock_start = clamp_scroll(selected_idx, filtered_sockets.len());
            if let Some(sock) = filtered_sockets.get(sock_start) {
                let local =
                    crate::output::format_socket_endpoint(sock.local_address(), sock.local_port());
                let remote = match (sock.remote_address(), sock.remote_port()) {
                    (Some(addr), Some(port)) => crate::output::format_socket_endpoint(addr, port),
                    _ => "*".to_owned(),
                };
                let ino = sock.inode().map_or("-".into(), |i| i.to_string());
                let _ = write!(
                    detail,
                    "--- Selected Socket [{}/{}]{filter_tag} ---\nProtocol: {}\nLocal Endpoint: {}\nRemote Endpoint: {}\nState: {}\nInode: {}\nNetwork Namespace: {}",
                    sock_start + 1,
                    filtered_sockets.len(),
                    sock.protocol().as_str(),
                    local,
                    remote,
                    sock.state().as_str(),
                    ino,
                    ns_desc
                );
            } else if let Some(q) = filter_query.filter(|_| !sockets.is_empty()) {
                let _ = write!(
                    detail,
                    "--- Selected Socket ---\nNo network sockets match filter \"{q}\" ({} total sockets)",
                    sockets.len()
                );
            } else if ifaces.is_empty() && routes.is_empty() {
                detail.push_str("No network sockets or interfaces collected");
            } else {
                detail.push_str("--- Selected Socket ---\nNo network sockets collected");
            }
        }
    }

    // Section 2: Network Interfaces Throughput & Errors
    if !ifaces.is_empty() {
        match filter_query {
            Some(q) => {
                let _ = write!(
                    detail,
                    "\n\n--- Network Interfaces Throughput & Errors [{}/{} matching \"{q}\"] ---",
                    filtered_ifaces.len(),
                    ifaces.len()
                );
            }
            None => detail.push_str("\n\n--- Network Interfaces Throughput & Errors ---"),
        }
        if filtered_ifaces.is_empty() {
            if let Some(q) = filter_query {
                let _ = write!(
                    detail,
                    "\nNo network interfaces match filter \"{q}\" ({} total interfaces)",
                    ifaces.len()
                );
            }
        } else {
            for iface in filtered_ifaces {
                detail.push_str("\n\n");
                write_interface_summary(&mut detail, iface, snapshot);
            }
        }
    }

    // Section 3: Active Routing Table
    if !routes.is_empty() {
        match filter_query {
            Some(q) => {
                let _ = write!(
                    detail,
                    "\n\n--- Active Routing Table [{}/{} matching \"{q}\"] ---",
                    filtered_routes.len(),
                    routes.len()
                );
            }
            None => {
                let _ = write!(
                    detail,
                    "\n\n--- Active Routing Table ({} routes) ---",
                    routes.len()
                );
            }
        }
        if filtered_routes.is_empty() {
            if let Some(q) = filter_query {
                let _ = write!(
                    detail,
                    "\nNo routes match filter \"{q}\" ({} total routes)",
                    routes.len()
                );
            }
        } else {
            for (i, route) in filtered_routes.iter().enumerate() {
                let dst = format!("{}/{}", route.destination(), route.prefix_len());
                let gw = route
                    .gateway()
                    .map_or("direct / on-link".into(), |g| g.to_string());
                let iface = route.interface();
                let metric = route.metric().map_or("-".into(), |m| m.to_string());
                let family = route.family().as_str();
                let _ = write!(
                    detail,
                    "\n[{}] {} via {} dev {} metric {} ({})",
                    i + 1,
                    dst,
                    gw,
                    iface,
                    metric,
                    family
                );
            }
        }
    } else {
        detail.push_str("\n\n--- Active Routing Table ---\nNo routes observed");
    }

    // Section 4: Diagnostics Status & Namespace Attribution
    let _ = write!(
        detail,
        "\n\n--- Diagnostics Status & Namespace Attribution ---\nNetwork Namespace: {}\nInterfaces: {} (dropped: {})\nRoutes: {} (dropped: {})\nSockets: {} (dropped: {})",
        ns_desc,
        report.interfaces_status().as_str(),
        report.dropped_interfaces(),
        report.routes_status().as_str(),
        report.dropped_routes(),
        report.sockets_status().as_str(),
        report.dropped_sockets(),
    );

    detail
}

/// Returns singular/plural noun for a block-device count.
const fn device_noun(count: usize) -> &'static str {
    if count == 1 {
        "device"
    } else {
        "devices"
    }
}

/// Consolidated rate-calculation status across observed block devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiskRateStatus {
    Available,
    AwaitingBaseline,
    Unavailable(&'static str),
}

/// Returns an explicit availability/empty explanation when no Disk I/O rows exist.
fn format_disk_io_unavailable_message(snapshot: &Snapshot) -> String {
    match find_metric(snapshot, "disk.state") {
        Some(obs) => match obs.state().available_value() {
            Some(MetricValue::Integer(0)) => {
                "No block devices observed in /proc/diskstats.".to_owned()
            }
            Some(_) => "Block-device entries omitted or absent from this snapshot.".to_owned(),
            None => format!(
                "Disk I/O {}: {}",
                obs.state().name(),
                obs.state().reason().unwrap_or("no reason reported")
            ),
        },
        None => "Block-device I/O telemetry not probed in this snapshot.".to_owned(),
    }
}

/// Classifies aggregate rate availability across block-device rows.
fn classify_disk_rate_status(disks: &[DiskIoRow<'_>]) -> DiskRateStatus {
    let any_rate_available = disks.iter().any(|row| {
        row.read_rate
            .and_then(metric_as_f64)
            .or_else(|| row.write_rate.and_then(metric_as_f64))
            .is_some()
    });
    if any_rate_available {
        return DiskRateStatus::Available;
    }
    let mut awaiting = false;
    let mut error_label: Option<&'static str> = None;
    for obs in disks
        .iter()
        .flat_map(|row| [row.read_rate, row.write_rate])
        .flatten()
    {
        match obs.state() {
            MetricState::TemporarilyUnavailable(_) => awaiting = true,
            MetricState::Error(_) => error_label = Some("rate error"),
            MetricState::PermissionDenied(_) if error_label.is_none() => {
                error_label = Some("rate denied");
            }
            MetricState::Unsupported(_) | MetricState::Disabled(_) | MetricState::Stale(_)
                if error_label.is_none() =>
            {
                error_label = Some("rate unavailable");
            }
            _ => {}
        }
    }
    if awaiting {
        DiskRateStatus::AwaitingBaseline
    } else if let Some(label) = error_label {
        DiskRateStatus::Unavailable(label)
    } else {
        DiskRateStatus::Available
    }
}

/// Formats a single-line Disk I/O summary for medium-height CPU & Memory layouts.
fn format_disk_io_compact_line(
    snapshot: &Snapshot,
    all_disks: &[DiskIoRow<'_>],
    filtered_disks: &[DiskIoRow<'_>],
    filter_query: Option<&str>,
) -> String {
    if all_disks.is_empty() {
        return format_disk_io_unavailable_message(snapshot);
    }
    if let Some(q) = filter_query {
        let total = all_disks.len();
        let matched = filtered_disks.len();
        if matched == 0 {
            return format!("Disk I/O: 0/{total} matching \"{q}\"");
        }
        match classify_disk_rate_status(filtered_disks) {
            DiskRateStatus::AwaitingBaseline => {
                return format!(
                    "Disk I/O ({matched}/{total} matching \"{q}\"): awaiting rate baseline"
                );
            }
            DiskRateStatus::Unavailable(label) => {
                return format!("Disk I/O ({matched}/{total} matching \"{q}\"): {label}");
            }
            DiskRateStatus::Available => {}
        }
    } else {
        let noun = device_noun(all_disks.len());
        match classify_disk_rate_status(filtered_disks) {
            DiskRateStatus::AwaitingBaseline => {
                return format!(
                    "Disk I/O: {} {noun} (awaiting rate baseline)",
                    all_disks.len()
                );
            }
            DiskRateStatus::Unavailable(label) => {
                return format!("Disk I/O: {} {noun} ({label})", all_disks.len());
            }
            DiskRateStatus::Available => {}
        }
    }
    let Some(first) = filtered_disks.first() else {
        return format_disk_io_unavailable_message(snapshot);
    };
    let lead = filtered_disks
        .iter()
        .find(|row| {
            row.read_rate
                .and_then(metric_as_f64)
                .or_else(|| row.write_rate.and_then(metric_as_f64))
                .is_some()
        })
        .unwrap_or(first);
    let read_rate = lead
        .read_rate
        .map_or_else(|| "-".into(), format_metric_rate);
    let write_rate = lead
        .write_rate
        .map_or_else(|| "-".into(), format_metric_rate);
    match filter_query {
        Some(q) => format!(
            "Disk I/O ({}/{} matching \"{q}\"): {} R {read_rate} / W {write_rate}",
            filtered_disks.len(),
            all_disks.len(),
            lead.device
        ),
        None => {
            let noun = device_noun(all_disks.len());
            format!(
                "Disk I/O ({} {noun}): {} R {read_rate} / W {write_rate}",
                all_disks.len(),
                lead.device
            )
        }
    }
}

/// Renders the scrollable Block Devices / Disk I/O panel inside Tab 2 (`CPU/Mem`).
fn draw_disk_io_panel(
    frame: &mut Frame<'_>,
    snapshot: &Snapshot,
    all_disks: &[DiskIoRow<'_>],
    filtered_disks: &[DiskIoRow<'_>],
    scroll: usize,
    filter_query: Option<&str>,
    area: Rect,
) {
    if all_disks.is_empty() {
        let msg = format_disk_io_unavailable_message(snapshot);
        frame.render_widget(
            Paragraph::new(msg).wrap(Wrap { trim: true }).block(
                Block::default()
                    .title(" Disk I/O (/proc/diskstats) ")
                    .borders(Borders::ALL),
            ),
            area,
        );
        return;
    }

    if filtered_disks.is_empty() {
        let total_all = all_disks.len();
        let noun = device_noun(total_all);
        let q = filter_query.unwrap_or("");
        let title = pick_fitting_title(
            area.width,
            &[&|| format!(" Disk I/O (0 of {total_all}) [Filter: \"{q}\"] ")],
            &|| format!(" Disk I/O (0/{total_all}) "),
        );
        let msg = format!("No block devices match filter \"{q}\" ({total_all} total {noun})");
        frame.render_widget(
            Paragraph::new(msg)
                .wrap(Wrap { trim: true })
                .block(Block::default().title(title).borders(Borders::ALL)),
            area,
        );
        return;
    }

    let visible_cap = area.height.saturating_sub(3).max(1) as usize;
    let total = filtered_disks.len();
    let total_all = all_disks.len();
    let start = clamp_scroll(scroll, total);
    let end = start.saturating_add(visible_cap).min(total);
    let (rate_tag, short_tag) = match classify_disk_rate_status(filtered_disks) {
        DiskRateStatus::Available => ("", ""),
        DiskRateStatus::AwaitingBaseline => (" [awaiting rate baseline]", " [baseline]"),
        DiskRateStatus::Unavailable("rate error") => (" [rate error]", " [rate err]"),
        DiskRateStatus::Unavailable("rate denied") => (" [rate denied]", " [denied]"),
        DiskRateStatus::Unavailable(_) => (" [rate unavailable]", " [no rate]"),
    };
    let noun = device_noun(total);
    let title = if let Some(q) = filter_query {
        let range_or_count = if total > visible_cap || start > 0 {
            format!("{}..{} of {total}", start + 1, end)
        } else {
            format!("({total} {noun})")
        };
        pick_fitting_title(
            area.width,
            &[
                &|| {
                    format!(" Disk I/O {range_or_count} (/proc/diskstats) [Filter: \"{q}\" ({total}/{total_all} matched)]{rate_tag} ")
                },
                &|| {
                    format!(" Disk I/O {range_or_count} [Filter: \"{q}\" ({total}/{total_all} matched)]{short_tag} ")
                },
                &|| format!(" Disk I/O ({total}/{total_all}) [Filter: \"{q}\"]{short_tag} "),
            ],
            &|| format!(" Disk I/O ({total}/{total_all}){short_tag} "),
        )
    } else {
        pick_fitting_title(
            area.width,
            &[&|| {
                if total > visible_cap || start > 0 {
                    format!(
                        " Disk I/O {}..{} of {} (/proc/diskstats){rate_tag} ",
                        start + 1,
                        end,
                        total
                    )
                } else {
                    format!(" Disk I/O ({total} {noun}, /proc/diskstats){rate_tag} ")
                }
            }],
            &|| {
                if total > visible_cap || start > 0 {
                    format!(" Disk I/O {}..{} of {}{short_tag} ", start + 1, end, total)
                } else {
                    format!(" Disk I/O ({total} {noun}){short_tag} ")
                }
            },
        )
    };

    let (headers, widths, table_rows): (Vec<&str>, Vec<Constraint>, Vec<Row>) = if area.width >= 70
    {
        (
            vec![
                "Device",
                "Read Rate",
                "Write Rate",
                "Total Read",
                "Total Write",
            ],
            vec![
                Constraint::Percentage(20),
                Constraint::Percentage(20),
                Constraint::Percentage(20),
                Constraint::Percentage(20),
                Constraint::Percentage(20),
            ],
            filtered_disks
                .iter()
                .skip(start)
                .take(visible_cap)
                .map(|disk| {
                    Row::new(vec![
                        disk.device.to_string(),
                        disk.read_rate
                            .map_or_else(|| "-".to_owned(), format_metric_rate),
                        disk.write_rate
                            .map_or_else(|| "-".to_owned(), format_metric_rate),
                        disk.read_bytes
                            .map_or_else(|| "-".to_owned(), format_metric_bytes),
                        disk.write_bytes
                            .map_or_else(|| "-".to_owned(), format_metric_bytes),
                    ])
                })
                .collect(),
        )
    } else {
        let headers = if area.width >= 48 {
            vec!["Device", "Read/s", "Write/s"]
        } else {
            vec!["Dev", "R/s", "W/s"]
        };
        (
            headers,
            vec![
                Constraint::Percentage(34),
                Constraint::Percentage(33),
                Constraint::Percentage(33),
            ],
            filtered_disks
                .iter()
                .skip(start)
                .take(visible_cap)
                .map(|disk| {
                    Row::new(vec![
                        disk.device.to_string(),
                        disk.read_rate
                            .map_or_else(|| "-".to_owned(), format_metric_rate),
                        disk.write_rate
                            .map_or_else(|| "-".to_owned(), format_metric_rate),
                    ])
                })
                .collect(),
        )
    };

    let table = Table::new(table_rows, widths)
        .header(Row::new(headers).style(Style::default().add_modifier(Modifier::BOLD)))
        .block(Block::default().title(title).borders(Borders::ALL));
    frame.render_widget(table, area);
}

/// Renders the dedicated CPU and Memory overview dashboard tab.
fn draw_cpu_mem(
    frame: &mut Frame<'_>,
    snapshot: &Snapshot,
    scroll: usize,
    filter_query: Option<&str>,
    area: Rect,
) {
    let cpu_busy = find_metric(snapshot, "cpu.busy.percent");
    let (cpu_pct, cpu_label) = match cpu_busy.map(MetricObservation::state) {
        Some(MetricState::Available(val)) => {
            let p = val.as_f64();
            let pct = p.clamp(0.0, 100.0) as u16;
            // 99.96 must not round up to a full 100.0 unless it is full.
            let shown = if p < 100.0 { p.min(99.9) } else { 100.0 };
            (pct, format!("{shown:.1}% [CPU Busy]"))
        }
        Some(MetricState::TemporarilyUnavailable(reason)) => (0, format!("CPU Busy: {reason}")),
        Some(state) => (0, format!("CPU Busy: {}", state.name())),
        None => (0, "CPU Busy: not probed".to_owned()),
    };

    let cpu_title = pick_fitting_title(
        area.width,
        &[
            &|| " Overall CPU Utilization (/proc/stat) ".to_owned(),
            &|| " CPU Utilization ".to_owned(),
        ],
        &|| " CPU ".to_owned(),
    );
    let cpu_gauge = Gauge::default()
        .block(Block::default().title(cpu_title).borders(Borders::ALL))
        .gauge_style(Style::default().add_modifier(Modifier::REVERSED))
        .percent(cpu_pct)
        .label(cpu_label);

    let mem_panel_width = if area.width >= 70 && area.height > 7 {
        area.width / 2
    } else {
        area.width
    };
    let mem_total = find_metric(snapshot, "memory.total.bytes");
    let mem_used = find_metric(snapshot, "memory.used.bytes");
    let mem_avail = find_metric(snapshot, "memory.available.bytes");

    let (mem_pct, mem_label) = match (
        mem_total.map(MetricObservation::state),
        mem_used.map(MetricObservation::state),
    ) {
        (Some(MetricState::Available(total_val)), Some(MetricState::Available(used_val))) => {
            let total = total_val.as_f64();
            let used = used_val.as_f64();
            let total_gib = total / 1_073_741_824.0;
            let used_gib = used / 1_073_741_824.0;
            let pct = if total > 0.0 {
                ((used / total) * 100.0).clamp(0.0, 100.0) as u16
            } else {
                0
            };
            let label = pick_fitting_title(
                mem_panel_width,
                &[
                    &|| {
                        let avail_str = match mem_avail.map(MetricObservation::state) {
                            Some(MetricState::Available(avail_val)) => {
                                format!("{:.2} GiB avail", avail_val.as_f64() / 1_073_741_824.0)
                            }
                            _ => "avail n/a".to_owned(),
                        };
                        format!("{used_gib:.2} GiB / {total_gib:.2} GiB ({pct}%, {avail_str})")
                    },
                    &|| {
                        let avail_str = match mem_avail.map(MetricObservation::state) {
                            Some(MetricState::Available(avail_val)) => {
                                format!("{:.1}G avail", avail_val.as_f64() / 1_073_741_824.0)
                            }
                            _ => "avail n/a".to_owned(),
                        };
                        format!("{used_gib:.1}/{total_gib:.1}G ({pct}%, {avail_str})")
                    },
                ],
                &|| format!("{used_gib:.1}/{total_gib:.1}G ({pct}%)"),
            );
            (pct, label)
        }
        _ => {
            let total_str = mem_total.map_or_else(|| "not probed".to_owned(), value_text);
            let used_str = mem_used.map_or_else(|| "not probed".to_owned(), value_text);
            (0, format!("RAM: used {used_str} / total {total_str}"))
        }
    };

    let mem_gauge = Gauge::default()
        .block(
            Block::default()
                .title(" Physical Memory (RAM) ")
                .borders(Borders::ALL),
        )
        .gauge_style(Style::default().add_modifier(Modifier::REVERSED))
        .percent(mem_pct)
        .label(mem_label);

    let swap_total = find_metric(snapshot, "swap.total.bytes");
    let swap_used = find_metric(snapshot, "swap.used.bytes");

    let (swap_pct, swap_label) = match (
        swap_total.map(MetricObservation::state),
        swap_used.map(MetricObservation::state),
    ) {
        (Some(MetricState::Available(total_val)), Some(MetricState::Available(used_val))) => {
            let total = total_val.as_f64();
            let used = used_val.as_f64();
            if total > 0.0 {
                let total_gib = total / 1_073_741_824.0;
                let used_gib = used / 1_073_741_824.0;
                let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as u16;
                let label = pick_fitting_title(
                    mem_panel_width,
                    &[&|| format!("{used_gib:.2} GiB / {total_gib:.2} GiB ({pct}%)")],
                    &|| format!("{used_gib:.1}/{total_gib:.1}G ({pct}%)"),
                );
                (pct, label)
            } else {
                (
                    0,
                    pick_fitting_title(
                        mem_panel_width,
                        &[&|| "No swap configured (0 B)".to_owned()],
                        &|| "No swap (0 B)".to_owned(),
                    ),
                )
            }
        }
        _ => {
            let total_str = swap_total.map_or_else(|| "not probed".to_owned(), value_text);
            let used_str = swap_used.map_or_else(|| "not probed".to_owned(), value_text);
            (0, format!("Swap: used {used_str} / total {total_str}"))
        }
    };

    let swap_gauge = Gauge::default()
        .block(Block::default().title(" Swap Space ").borders(Borders::ALL))
        .gauge_style(Style::default().add_modifier(Modifier::REVERSED))
        .percent(swap_pct)
        .label(swap_label);

    if area.height <= 7 {
        let rows = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(area);
        frame.render_widget(cpu_gauge, rows[0]);
        frame.render_widget(mem_gauge, rows[1]);
        return;
    }

    if area.height < 14 {
        let rows = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(1),
        ])
        .split(area);
        frame.render_widget(cpu_gauge, rows[0]);
        if area.width >= 70 {
            let cols = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(rows[1]);
            frame.render_widget(mem_gauge, cols[0]);
            frame.render_widget(swap_gauge, cols[1]);
        } else {
            frame.render_widget(mem_gauge, rows[1]);
        }
        let psi_cpu = metric_display(find_metric(snapshot, "pressure.cpu.some.avg10.percent"));
        let psi_mem = metric_display(find_metric(snapshot, "pressure.memory.some.avg10.percent"));
        let psi_io = metric_display(find_metric(snapshot, "pressure.io.some.avg10.percent"));
        let psi_text = if area.width >= 60 {
            format!("PSI avg10: CPU {psi_cpu} | Mem {psi_mem} | I/O {psi_io}")
        } else {
            format!("PSI CPU: {psi_cpu}\nMem: {psi_mem} | I/O: {psi_io}")
        };
        frame.render_widget(
            Paragraph::new(psi_text).wrap(Wrap { trim: true }).block(
                Block::default()
                    .title(" Pressure Stalls ")
                    .borders(Borders::ALL),
            ),
            rows[2],
        );
        return;
    }

    let disk_rows = collect_disk_io_rows(snapshot);
    let filtered_disks = filter_disk_io_rows(&disk_rows, filter_query);

    let psi_cpu = metric_display(find_metric(snapshot, "pressure.cpu.some.avg10.percent"));
    let psi_mem = metric_display(find_metric(snapshot, "pressure.memory.some.avg10.percent"));
    let psi_io = metric_display(find_metric(snapshot, "pressure.io.some.avg10.percent"));

    let load1 = metric_display(find_metric(snapshot, "load.1m"));
    let load5 = metric_display(find_metric(snapshot, "load.5m"));
    let load15 = metric_display(find_metric(snapshot, "load.15m"));
    let uptime =
        match find_metric(snapshot, "uptime.seconds").and_then(|m| m.state().available_value()) {
            Some(MetricValue::Number(s)) => format_uptime_duration(*s),
            Some(MetricValue::Integer(s)) => format_uptime_duration(*s as f64),
            _ => metric_display(find_metric(snapshot, "uptime.seconds")),
        };

    let mut psi_load_lines = if area.width >= 70 {
        vec![
            Line::from(format!(
                "PSI Stall avg10: CPU {psi_cpu}  │  Mem {psi_mem}  │  I/O {psi_io}"
            )),
            Line::from(format!(
                "Load Average: 1m: {load1}  5m: {load5}  15m: {load15}  │  Uptime: {uptime}"
            )),
        ]
    } else if area.width >= 48 {
        vec![
            Line::from(format!(
                "PSI avg10: CPU {psi_cpu} | Mem {psi_mem} | IO {psi_io}"
            )),
            Line::from(format!("Load: {load1} {load5} {load15} │ Up: {uptime}")),
        ]
    } else {
        vec![
            Line::from(format!("PSI: C:{psi_cpu} M:{psi_mem} IO:{psi_io}")),
            Line::from(format!("Load: {load1} {load5} {load15}")),
            Line::from(format!("Uptime: {uptime}")),
        ]
    };

    let inner_width = area.width.saturating_sub(2);
    let psi_base_lines = Paragraph::new(psi_load_lines.clone())
        .wrap(Wrap { trim: true })
        .line_count(inner_width) as u16;
    let psi_height = psi_base_lines.saturating_add(2);
    // Reserve 10 fixed rows (CPU 3, Mem/Swap 3, CPU Ticks 4) + psi_height + min 5 for Disk I/O.
    let show_disk_panel = area.height >= 10_u16.saturating_add(psi_height).saturating_add(5);
    if !show_disk_panel {
        let compact = Line::from(format_disk_io_compact_line(
            snapshot,
            &disk_rows,
            &filtered_disks,
            filter_query,
        ));
        let compact_lines = Paragraph::new(compact.clone())
            .wrap(Wrap { trim: true })
            .line_count(inner_width) as u16;
        if area.height.saturating_sub(12) >= psi_base_lines.saturating_add(compact_lines) {
            psi_load_lines.push(compact);
        }
    }

    let constraints: Vec<Constraint> = if show_disk_panel {
        vec![
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(4),
            Constraint::Length(psi_height),
            Constraint::Min(5),
        ]
    } else {
        vec![
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(4),
            Constraint::Min(4),
        ]
    };
    let rows = Layout::vertical(constraints).split(area);

    frame.render_widget(cpu_gauge, rows[0]);

    if area.width >= 70 {
        let cols = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[1]);
        frame.render_widget(mem_gauge, cols[0]);
        frame.render_widget(swap_gauge, cols[1]);
    } else {
        frame.render_widget(mem_gauge, rows[1]);
    }

    let user = metric_display(find_metric(snapshot, "cpu.user.ticks"));
    let system = metric_display(find_metric(snapshot, "cpu.system.ticks"));
    let idle = metric_display(find_metric(snapshot, "cpu.idle.ticks"));
    let iowait = metric_display(find_metric(snapshot, "cpu.iowait.ticks"));
    let steal = metric_display(find_metric(snapshot, "cpu.steal.ticks"));
    let nice = metric_display(find_metric(snapshot, "cpu.nice.ticks"));

    let ticks_lines = if area.width >= 70 {
        vec![
            Line::from(format!("User: {user}   System: {system}   Idle: {idle}")),
            Line::from(format!(
                "I/O Wait: {iowait}   Steal: {steal}   Nice: {nice}"
            )),
        ]
    } else if area.width >= 48 {
        vec![
            Line::from(format!("usr: {user}  sys: {system}  idl: {idle}")),
            Line::from(format!("iow: {iowait}  stl: {steal}  nic: {nice}")),
        ]
    } else {
        vec![
            Line::from(format!("u:{user} s:{system} i:{idle}")),
            Line::from(format!("w:{iowait} st:{steal} ni:{nice}")),
        ]
    };

    let ticks_paragraph = Paragraph::new(ticks_lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" CPU Ticks (/proc/stat) ")
            .borders(Borders::ALL),
    );
    frame.render_widget(ticks_paragraph, rows[2]);

    let psi_title = pick_fitting_title(
        rows[3].width,
        &[
            &|| " PSI & Load (/proc/pressure & /proc/loadavg) ".to_owned(),
            &|| " PSI & Load ".to_owned(),
        ],
        &|| " Load ".to_owned(),
    );
    let psi_load_paragraph = Paragraph::new(psi_load_lines)
        .wrap(Wrap { trim: true })
        .block(Block::default().title(psi_title).borders(Borders::ALL));
    frame.render_widget(psi_load_paragraph, rows[3]);

    if show_disk_panel {
        draw_disk_io_panel(
            frame,
            snapshot,
            &disk_rows,
            &filtered_disks,
            scroll,
            filter_query,
            rows[4],
        );
    }
}

/// Visible range and collection counts for a scrollable Network panel.
#[derive(Clone, Copy)]
struct CollectionWindow {
    start: usize,
    end: usize,
    matched: usize,
    total: usize,
}

/// Builds a border-safe title for a scrollable Network subpanel (`Interfaces`, `Routes`, or `Sockets`).
fn network_panel_title(
    panel: NetworkPanel,
    area_width: u16,
    win: CollectionWindow,
    filter_query: Option<&str>,
    focused: bool,
) -> String {
    let kind = panel.label();
    let focus_tag = if focused { " *" } else { "" };
    if win.total == 0 {
        return pick_fitting_title(
            area_width,
            &[&|| format!(" {kind} (0){focus_tag} ")],
            &|| format!(" {kind} (0) "),
        );
    }
    if win.matched == 0 {
        let q = filter_query.unwrap_or("");
        return pick_fitting_title(
            area_width,
            &[
                &|| format!(" {kind} (0 of {}) [Filter: \"{q}\"]{focus_tag} ", win.total),
                &|| format!(" {kind} (0/{}){focus_tag} ", win.total),
            ],
            &|| format!(" {kind} (0/{}) ", win.total),
        );
    }
    let show_range = win.start > 0 || win.end < win.matched || panel == NetworkPanel::Sockets;
    let range_or_count = if show_range {
        format!("{}..{} of {}", win.start + 1, win.end, win.matched)
    } else {
        format!("({})", win.matched)
    };
    if let Some(q) = filter_query {
        return pick_fitting_title(
            area_width,
            &[
                &|| {
                    format!(
                        " {kind} {range_or_count} [Filter: \"{q}\" ({}/{} matched)]{focus_tag} ",
                        win.matched, win.total
                    )
                },
                &|| {
                    format!(
                        " {kind} ({}/{}) [Filter: \"{q}\"]{focus_tag} ",
                        win.matched, win.total
                    )
                },
                &|| format!(" {kind} ({}/{}){focus_tag} ", win.matched, win.total),
            ],
            &|| format!(" {kind} ({}/{}) ", win.matched, win.total),
        );
    }
    if show_range {
        let visible = win.end.saturating_sub(win.start);
        pick_fitting_title(
            area_width,
            &[&|| format!(" {kind} {range_or_count}{focus_tag} "), &|| {
                format!(" {kind} ({visible}/{}){focus_tag} ", win.total)
            }],
            &|| format!(" {kind} ({visible}/{}) ", win.total),
        )
    } else {
        pick_fitting_title(
            area_width,
            &[&|| format!(" {kind} ({}){focus_tag} ", win.total)],
            &|| format!(" {kind} ({}) ", win.total),
        )
    }
}

/// Builds a bordered Block with monochrome bold emphasis when focused.
fn network_panel_block<'a>(title: String, focused: bool) -> Block<'a> {
    let block = Block::default().title(title).borders(Borders::ALL);
    if focused {
        let bold = Style::default().add_modifier(Modifier::BOLD);
        block.border_style(bold).title_style(bold)
    } else {
        block
    }
}

/// Compact status tag used when Network diagnostic status bar narrows below 145 columns.
fn availability_short_tag(status: &SourceAvailability) -> &'static str {
    match status {
        SourceAvailability::Available => "ok",
        SourceAvailability::Unsupported(_) => "unsupp",
        SourceAvailability::Disabled(_) => "off",
        SourceAvailability::PermissionDenied(_) => "denied",
        SourceAvailability::TemporarilyUnavailable(_) => "temp",
        SourceAvailability::Error(_) => "err",
    }
}

/// Formats Network tab top diagnostics summary using width-checked candidate selection across 35..170+ columns.
fn format_network_summary_text(
    report: &lidb_core::network::NetworkReport,
    network_panel: NetworkPanel,
    width: u16,
) -> String {
    let focus = network_panel.label();
    let ns_desc = match report.namespace() {
        Some(ns) => match ns.inode() {
            Some(ino) => format!("Namespace: {} (inode: {ino})", ns.name()),
            None => format!("Namespace: {}", ns.name()),
        },
        None => "Namespace: default / not identified".to_owned(),
    };
    let ns_compact = match report.namespace() {
        Some(ns) => match ns.inode() {
            Some(ino) => format!("ns:{} ({ino})", ns.name()),
            None => format!("ns:{}", ns.name()),
        },
        None => "ns:default".to_owned(),
    };
    let ns_name_only = match report.namespace() {
        Some(ns) => format!("ns:{}", ns.name()),
        None => "ns:default".to_owned(),
    };
    let if_tag = availability_short_tag(report.interfaces_status());
    let rt_tag = availability_short_tag(report.routes_status());
    let sk_tag = availability_short_tag(report.sockets_status());

    pick_fitting_title(
        width,
        &[
            &|| {
                format!(
                    "{ns_desc} │ Focus[s]: {focus} │ Ifaces: {} (dropped: {}) │ Routes: {} (dropped: {}) │ Sockets: {} (dropped: {})",
                    report.interfaces_status().as_str(),
                    report.dropped_interfaces(),
                    report.routes_status().as_str(),
                    report.dropped_routes(),
                    report.sockets_status().as_str(),
                    report.dropped_sockets(),
                )
            },
            &|| {
                format!(
                    "{ns_compact} │ Focus[s]: {focus} │ I:{if_tag}({}) R:{rt_tag}({}) S:{sk_tag}({})",
                    report.dropped_interfaces(),
                    report.dropped_routes(),
                    report.dropped_sockets(),
                )
            },
            &|| format!("{ns_compact} │ Focus[s]: {focus} │ I:{if_tag} R:{rt_tag} S:{sk_tag}"),
            &|| format!("{ns_compact} │ Focus[s]: {focus}"),
            &|| format!("{ns_name_only} │ Focus[s]: {focus}"),
        ],
        &|| format!("Focus[s]: {focus}"),
    )
}

/// Renders the dedicated Network overview dashboard tab.
#[allow(clippy::too_many_arguments)]
fn draw_network(
    frame: &mut Frame<'_>,
    network: Option<&lidb_core::network::NetworkReport>,
    snapshot: Option<&Snapshot>,
    network_panel: NetworkPanel,
    iface_scroll: usize,
    route_scroll: usize,
    socket_scroll: usize,
    filter_query: Option<&str>,
    area: Rect,
) {
    let Some(report) = network else {
        frame.render_widget(
            Paragraph::new("Reading local procfs network tables; awaiting next sample.")
                .wrap(Wrap { trim: true })
                .block(Block::default().title(" Network ").borders(Borders::ALL)),
            area,
        );
        return;
    };

    let ifaces = report.interfaces();
    let filtered_ifaces: Vec<&InterfaceRecord> = match filter_query {
        Some(q) => ifaces
            .iter()
            .filter(|iface| filter_matches_interface(iface, snapshot, q))
            .collect(),
        None => ifaces.iter().collect(),
    };
    let iface_count = filtered_ifaces.len();
    let total_iface_count = ifaces.len();

    let routes = report.routes();
    let filtered_routes: Vec<&RouteRecord> = match filter_query {
        Some(q) => routes
            .iter()
            .filter(|route| filter_matches_route(route, q))
            .collect(),
        None => routes.iter().collect(),
    };
    let route_count = filtered_routes.len();
    let total_route_count = routes.len();

    let sockets = report.sockets();
    let filtered_sockets: Vec<&SocketRecord> = match filter_query {
        Some(q) => sockets
            .iter()
            .filter(|s| filter_matches_socket(s, q))
            .collect(),
        None => sockets.iter().collect(),
    };
    let socket_count = filtered_sockets.len();
    let total_socket_count = sockets.len();

    let ns_desc = match report.namespace() {
        Some(ns) => match ns.inode() {
            Some(ino) => format!("Namespace: {} (inode: {ino})", ns.name()),
            None => format!("Namespace: {}", ns.name()),
        },
        None => "Namespace: default / not identified".to_owned(),
    };

    if area.height <= 10 {
        let count_status =
            |matched: usize, total: usize, status: &SourceAvailability| match filter_query {
                Some(q) if total > 0 => {
                    format!("{matched}/{total} matching \"{q}\" ({})", status.as_str())
                }
                _ => format!("{total} ({})", status.as_str()),
            };
        let ifaces_desc = count_status(iface_count, total_iface_count, report.interfaces_status());
        let routes_desc = count_status(route_count, total_route_count, report.routes_status());
        let sock_desc = count_status(socket_count, total_socket_count, report.sockets_status());
        let text = format!(
            "Ifaces: {ifaces_desc} │ Routes: {routes_desc}\nSockets: {sock_desc}\n{ns_desc}"
        );
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: true }).block(
                Block::default()
                    .title(" Network Overview ")
                    .borders(Borders::ALL),
            ),
            area,
        );
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(3),
        Constraint::Percentage(45),
        Constraint::Percentage(55),
    ])
    .split(area);

    let summary_text = format_network_summary_text(report, network_panel, rows[0].width);
    let summary_widget = Paragraph::new(summary_text).block(
        Block::default()
            .title(" Network Diagnostics Status ")
            .borders(Borders::ALL),
    );
    frame.render_widget(summary_widget, rows[0]);

    let (iface_area, route_area) = if rows[1].width >= 80 {
        let cols = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[1]);
        (cols[0], cols[1])
    } else {
        let split_rows = Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[1]);
        (split_rows[0], split_rows[1])
    };
    let iface_data_cap = iface_area.height.saturating_sub(3).max(1) as usize;
    let route_data_cap = route_area.height.saturating_sub(3).max(1) as usize;

    let iface_start = clamp_scroll(iface_scroll, iface_count);
    let iface_end = iface_start.saturating_add(iface_data_cap).min(iface_count);
    let iface_focused = network_panel == NetworkPanel::Interfaces;
    let iface_title = network_panel_title(
        NetworkPanel::Interfaces,
        iface_area.width,
        CollectionWindow {
            start: iface_start,
            end: iface_end,
            matched: iface_count,
            total: total_iface_count,
        },
        filter_query,
        iface_focused,
    );
    let iface_block = network_panel_block(iface_title, iface_focused);

    if total_iface_count > 0 && iface_count == 0 {
        let q = filter_query.unwrap_or("");
        frame.render_widget(
            Paragraph::new(format!(
                "No network interfaces match filter \"{q}\" ({total_iface_count} total)."
            ))
            .wrap(Wrap { trim: true })
            .block(iface_block),
            iface_area,
        );
    } else {
        let show_health = iface_area.width >= 60;
        let show_speed = iface_area.width >= 76;
        let (headers, widths): (Vec<&str>, Vec<Constraint>) = if show_speed {
            (
                vec![
                    "Name", "State", "MTU", "Speed", "RX Rate", "TX Rate", "Err/Drop",
                ],
                vec![
                    Constraint::Percentage(15),
                    Constraint::Percentage(10),
                    Constraint::Percentage(9),
                    Constraint::Percentage(10),
                    Constraint::Percentage(21),
                    Constraint::Percentage(21),
                    Constraint::Percentage(14),
                ],
            )
        } else if show_health {
            (
                vec!["Name", "State", "MTU", "RX Rate", "TX Rate", "Err/Drop"],
                vec![
                    Constraint::Percentage(18),
                    Constraint::Percentage(14),
                    Constraint::Percentage(10),
                    Constraint::Percentage(21),
                    Constraint::Percentage(21),
                    Constraint::Percentage(16),
                ],
            )
        } else {
            (
                vec!["Name", "State", "RX Rate", "TX Rate"],
                vec![
                    Constraint::Percentage(28),
                    Constraint::Percentage(20),
                    Constraint::Percentage(26),
                    Constraint::Percentage(26),
                ],
            )
        };

        let iface_rows: Vec<Row> = filtered_ifaces
            .iter()
            .skip(iface_start)
            .take(iface_data_cap)
            .map(|iface| {
                let name = iface.name();
                let (rx_rate, tx_rate) = interface_rates(name, snapshot);
                let (err_drop, has_issues) = interface_error_drop_summary(name, snapshot);
                let mut cells = vec![name.to_owned(), iface.oper_state().as_str().to_owned()];
                if show_health {
                    cells.push(iface.mtu().map_or("-".into(), |m| m.to_string()));
                }
                if show_speed {
                    cells.push(format_interface_speed(iface.speed_mbps()));
                }
                cells.push(rx_rate);
                cells.push(tx_rate);
                if show_health {
                    cells.push(err_drop);
                }
                let row = Row::new(cells);
                if has_issues {
                    row.style(Style::default().add_modifier(Modifier::BOLD))
                } else {
                    row
                }
            })
            .collect();

        let iface_table = Table::new(iface_rows, widths)
            .header(Row::new(headers).style(Style::default().add_modifier(Modifier::BOLD)))
            .block(iface_block);
        frame.render_widget(iface_table, iface_area);
    }

    let route_start = clamp_scroll(route_scroll, route_count);
    let route_end = route_start.saturating_add(route_data_cap).min(route_count);
    let route_focused = network_panel == NetworkPanel::Routes;
    let route_title = network_panel_title(
        NetworkPanel::Routes,
        route_area.width,
        CollectionWindow {
            start: route_start,
            end: route_end,
            matched: route_count,
            total: total_route_count,
        },
        filter_query,
        route_focused,
    );
    let route_block = network_panel_block(route_title, route_focused);

    if total_route_count > 0 && route_count == 0 {
        let q = filter_query.unwrap_or("");
        frame.render_widget(
            Paragraph::new(format!(
                "No routes match filter \"{q}\" ({total_route_count} total)."
            ))
            .wrap(Wrap { trim: true })
            .block(route_block),
            route_area,
        );
    } else {
        let show_metric = route_area.width >= 52;
        let iface_width = if route_area.width >= 68 {
            15
        } else if show_metric {
            11
        } else {
            9
        };
        let (headers, widths): (Vec<&str>, Vec<Constraint>) = if show_metric {
            (
                vec!["Destination", "Gateway", "Iface", "Metric"],
                vec![
                    Constraint::Fill(3),
                    Constraint::Fill(2),
                    Constraint::Length(iface_width),
                    Constraint::Length(6),
                ],
            )
        } else {
            (
                vec!["Destination", "Gateway", "Iface"],
                vec![
                    Constraint::Fill(3),
                    Constraint::Fill(2),
                    Constraint::Length(iface_width),
                ],
            )
        };
        let route_rows: Vec<Row> = filtered_routes
            .iter()
            .skip(route_start)
            .take(route_data_cap)
            .map(|route| {
                let dst = format!("{}/{}", route.destination(), route.prefix_len());
                let gw = route.gateway().map_or("-".into(), |g| g.to_string());
                let iface = route.interface().to_string();
                let mut cells = vec![dst, gw, iface];
                if show_metric {
                    cells.push(route.metric().map_or("-".into(), |m| m.to_string()));
                }
                Row::new(cells)
            })
            .collect();

        let route_table = Table::new(route_rows, widths)
            .header(Row::new(headers).style(Style::default().add_modifier(Modifier::BOLD)))
            .block(route_block);
        frame.render_widget(route_table, route_area);
    }

    let sock_data_cap = rows[2].height.saturating_sub(3).max(1) as usize;
    let start = clamp_scroll(socket_scroll, socket_count);
    let end = start.saturating_add(sock_data_cap).min(socket_count);
    let sock_focused = network_panel == NetworkPanel::Sockets;
    let title = network_panel_title(
        NetworkPanel::Sockets,
        rows[2].width,
        CollectionWindow {
            start,
            end,
            matched: socket_count,
            total: total_socket_count,
        },
        filter_query,
        sock_focused,
    );
    let socket_block = network_panel_block(title, sock_focused);

    if total_socket_count > 0 && socket_count == 0 {
        if let Some(q) = filter_query {
            frame.render_widget(
                Paragraph::new(format!(
                    "No network sockets match filter \"{q}\" ({total_socket_count} total sockets)."
                ))
                .wrap(Wrap { trim: true })
                .block(socket_block),
                rows[2],
            );
            return;
        }
    }

    let wide_sockets = rows[2].width >= 76;
    let medium_sockets = rows[2].width >= 50;
    let (sock_headers, sock_widths): (Vec<&str>, Vec<Constraint>) = if wide_sockets {
        (
            vec!["Proto", "Local", "Remote", "State", "Inode"],
            vec![
                Constraint::Length(5),
                Constraint::Fill(1),
                Constraint::Fill(1),
                Constraint::Length(12),
                Constraint::Length(10),
            ],
        )
    } else if medium_sockets {
        (
            vec!["Proto", "Endpoints", "State", "Inode"],
            vec![
                Constraint::Length(5),
                Constraint::Fill(1),
                Constraint::Length(11),
                Constraint::Length(10),
            ],
        )
    } else {
        (
            vec!["Proto", "Endpoints", "State"],
            vec![
                Constraint::Length(5),
                Constraint::Fill(1),
                Constraint::Length(11),
            ],
        )
    };

    let sock_rows: Vec<Row> = filtered_sockets
        .iter()
        .skip(start)
        .take(sock_data_cap)
        .map(|sock| {
            let proto = sock.protocol().as_str().to_string();
            let local =
                crate::output::format_socket_endpoint(sock.local_address(), sock.local_port());
            let remote = match (sock.remote_address(), sock.remote_port()) {
                (Some(addr), Some(port)) => crate::output::format_socket_endpoint(addr, port),
                _ => "*".to_owned(),
            };
            let state = sock.state().as_str().to_string();
            let ino = sock.inode().map_or("-".into(), |i| i.to_string());
            if wide_sockets {
                Row::new(vec![proto, local, remote, state, ino])
            } else if medium_sockets {
                Row::new(vec![proto, format!("{local} -> {remote}"), state, ino])
            } else {
                Row::new(vec![proto, format!("{local} -> {remote}"), state])
            }
        })
        .collect();

    let sock_table = Table::new(sock_rows, sock_widths)
        .header(Row::new(sock_headers).style(Style::default().add_modifier(Modifier::BOLD)))
        .block(socket_block);

    frame.render_widget(sock_table, rows[2]);
}

/// Formats an eBPF socket state transition (`old -> new`, `-> new`, `old ->`, or `-`).
fn format_ebpf_transition(event: &EbpfLifecycleEvent) -> String {
    match (event.old_state(), event.new_state()) {
        (Some(old), Some(new)) => format!("{} -> {}", old.as_str(), new.as_str()),
        (None, Some(new)) => format!("-> {}", new.as_str()),
        (Some(old), None) => format!("{} ->", old.as_str()),
        (None, None) => "-".to_owned(),
    }
}

fn draw_ebpf(
    frame: &mut Frame<'_>,
    ebpf: Option<&EbpfReport>,
    scroll: usize,
    filter_query: Option<&str>,
    area: Rect,
) {
    let Some(report) = ebpf else {
        frame.render_widget(
            Paragraph::new(
                "eBPF lifecycle tracing is off.\n\n\
                 The live eBPF loader is not built yet, so no events are captured.\n\
                 Run lidash tui --ebpf to see the capability probe result.",
            )
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .title(" eBPF Socket Lifecycle Tracing ")
                    .borders(Borders::ALL),
            ),
            area,
        );
        return;
    };

    match report.status() {
        SourceAvailability::Disabled(reason) => {
            let msg = format!("eBPF collection is disabled: {reason}\nPass --ebpf to enable.");
            frame.render_widget(
                Paragraph::new(msg).wrap(Wrap { trim: true }).block(
                    Block::default()
                        .title(" eBPF Socket Lifecycle Tracing ")
                        .borders(Borders::ALL),
                ),
                area,
            );
            return;
        }
        SourceAvailability::PermissionDenied(reason) => {
            let msg = format!(
                "Permission denied: {reason}\n\n\
                 eBPF tracepoints require elevated capabilities:\n\
                 - CAP_BPF or CAP_SYS_ADMIN (root)\n\
                 Running unprivileged safely falls back without crashing."
            );
            frame.render_widget(
                Paragraph::new(msg).wrap(Wrap { trim: true }).block(
                    Block::default()
                        .title(" eBPF Permission Denied ")
                        .borders(Borders::ALL),
                ),
                area,
            );
            return;
        }
        SourceAvailability::Unsupported(reason) => {
            let msg = format!(
                "eBPF unsupported on this platform: {reason}\n\n\
                 Supported platform requirements:\n\
                 - Linux kernel 4.16+\n\
                 - Kernel BTF (/sys/kernel/btf/vmlinux)"
            );
            frame.render_widget(
                Paragraph::new(msg).wrap(Wrap { trim: true }).block(
                    Block::default()
                        .title(" eBPF Unsupported ")
                        .borders(Borders::ALL),
                ),
                area,
            );
            return;
        }
        _ => {}
    }

    let events = report.events();
    let filtered_events: Vec<&EbpfLifecycleEvent> = match filter_query {
        Some(q) => events
            .iter()
            .filter(|e| filter_matches_ebpf(e, q))
            .collect(),
        None => events.iter().collect(),
    };
    let event_count = filtered_events.len();
    let total_event_count = events.len();
    let events_label = match filter_query {
        Some(q) => format!("{event_count}/{total_event_count} matching \"{q}\""),
        None => format!("{total_event_count}"),
    };

    let summary_text = format!(
        "Tracepoint: sock:inet_sock_set_state │ Status: {} │ Events: {events_label} (dropped: {}) │ Ringbuf: 256KB",
        report.status().as_str(),
        report.dropped_events(),
    );

    if area.height <= 10 {
        let text = format!(
            "{summary_text}\nEvents: {events_label}\nMode: {}",
            mode_name(report.mode())
        );
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: true }).block(
                Block::default()
                    .title(" eBPF Lifecycle Overview ")
                    .borders(Borders::ALL),
            ),
            area,
        );
        return;
    }

    let rows = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(area);

    let summary_widget = Paragraph::new(summary_text).block(
        Block::default()
            .title(" eBPF Socket Lifecycle Status ")
            .borders(Borders::ALL),
    );
    frame.render_widget(summary_widget, rows[0]);

    if events.is_empty() {
        frame.render_widget(
            Paragraph::new("No TCP lifecycle events observed yet. Monitoring tracepoint sock:inet_sock_set_state...")
                .wrap(Wrap { trim: true })
                .block(
                    Block::default()
                        .title(" eBPF Lifecycle Events (0) ")
                        .borders(Borders::ALL),
                ),
            rows[1],
        );
        return;
    }

    if event_count == 0 {
        let q = filter_query.unwrap_or("");
        let msg = format!(
            "No eBPF events match filter \"{q}\" ({total_event_count} total events observed)."
        );
        let title = pick_fitting_title(
            rows[1].width,
            &[&|| format!(" Events (0 of {total_event_count}) [Filter: \"{q}\"] ")],
            &|| format!(" Events (0/{total_event_count}) "),
        );
        frame.render_widget(
            Paragraph::new(msg)
                .wrap(Wrap { trim: true })
                .block(Block::default().title(title).borders(Borders::ALL)),
            rows[1],
        );
        return;
    }

    let data_cap = rows[1].height.saturating_sub(3).max(1) as usize;
    let start = clamp_scroll(scroll, event_count);
    let end = start.saturating_add(data_cap).min(event_count);

    let full_ebpf = rows[1].width >= 110;
    let medium_ebpf = rows[1].width >= 78;
    let (headers, widths): (Vec<&str>, Vec<Constraint>) = if full_ebpf {
        (
            vec![
                "Event",
                "Process",
                "Family",
                "Source",
                "Destination",
                "Transition",
                "RTT",
            ],
            vec![
                Constraint::Length(14),
                Constraint::Length(16),
                Constraint::Length(6),
                Constraint::Fill(1),
                Constraint::Fill(1),
                Constraint::Length(24),
                Constraint::Length(8),
            ],
        )
    } else if medium_ebpf {
        (
            vec![
                "Event",
                "Process",
                "Source",
                "Destination",
                "Transition",
                "RTT",
            ],
            vec![
                Constraint::Length(14),
                Constraint::Length(13),
                Constraint::Fill(1),
                Constraint::Fill(1),
                Constraint::Length(23),
                Constraint::Length(7),
            ],
        )
    } else if rows[1].width >= 52 {
        (
            vec!["Event", "Process", "Endpoints", "RTT"],
            vec![
                Constraint::Length(14),
                Constraint::Length(13),
                Constraint::Fill(1),
                Constraint::Length(7),
            ],
        )
    } else {
        (
            vec!["Event", "Process", "Endpoints", "RTT"],
            vec![
                Constraint::Length(9),
                Constraint::Length(10),
                Constraint::Fill(1),
                Constraint::Length(6),
            ],
        )
    };

    let table_rows: Vec<Row> = filtered_events
        .iter()
        .skip(start)
        .take(data_cap)
        .map(|event| {
            let event_type = event.event_type().as_str().to_string();
            let comm_pid = format!("{} [{}]", event.comm(), event.pid());
            let src =
                crate::output::format_socket_endpoint(event.local_address(), event.local_port());
            let dst =
                crate::output::format_socket_endpoint(event.remote_address(), event.remote_port());
            let rtt = event
                .round_trip_us()
                .map_or("-".to_string(), |us| format!("{:.1}ms", us as f64 / 1000.0));
            if full_ebpf {
                Row::new(vec![
                    event_type,
                    comm_pid,
                    event.family().as_str().to_string(),
                    src,
                    dst,
                    format_ebpf_transition(event),
                    rtt,
                ])
            } else if medium_ebpf {
                Row::new(vec![
                    event_type,
                    comm_pid,
                    src,
                    dst,
                    format_ebpf_transition(event),
                    rtt,
                ])
            } else {
                Row::new(vec![event_type, comm_pid, format!("{src} -> {dst}"), rtt])
            }
        })
        .collect();

    let title = match filter_query {
        Some(q) => pick_fitting_title(
            rows[1].width,
            &[
                &|| {
                    format!(
                        " Events {}..{} of {event_count} [Filter: \"{q}\" ({event_count}/{total_event_count} matched)] ",
                        start.saturating_add(1),
                        end
                    )
                },
                &|| format!(" Events ({event_count}/{total_event_count}) [Filter: \"{q}\"] "),
            ],
            &|| format!(" Events ({event_count}/{total_event_count}) "),
        ),
        None => pick_fitting_title(
            rows[1].width,
            &[&|| {
                format!(
                    " Events {}..{} of {event_count} ",
                    start.saturating_add(1),
                    end
                )
            }],
            &|| format!(" Events ({}/{event_count}) ", end.saturating_sub(start)),
        ),
    };

    let table = Table::new(table_rows, widths)
        .header(Row::new(headers).style(Style::default().add_modifier(Modifier::BOLD)))
        .block(Block::default().title(title).borders(Borders::ALL));
    frame.render_widget(table, rows[1]);
}

struct TerminalGuard;
impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        // Install the guard before fallible alternate-screen initialization.
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

/// Restores terminal raw mode and screen settings.
fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
}

/// Fetches the latest collection update from the background worker.
/// Sampling continues while paused: updates keep entering bounded history and
/// `push_update` pins the viewed sample, so history replay can step through
/// samples collected during the pause instead of losing them in the mailbox.
pub(crate) fn update_from_worker(view: &mut View, worker: &Worker) -> io::Result<()> {
    if let Some(update) = worker.take_latest()? {
        view.push_update(update);
    }
    Ok(())
}

struct SignalGuard {
    stop: Arc<AtomicBool>,
    ids: Vec<signal_hook::SigId>,
}

impl SignalGuard {
    fn register() -> io::Result<Self> {
        let mut guard = Self {
            stop: Arc::new(AtomicBool::new(false)),
            ids: Vec::new(),
        };
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            guard.ids.push(signal_hook::flag::register(
                signal,
                Arc::clone(&guard.stop),
            )?);
        }
        Ok(guard)
    }
}

impl Drop for SignalGuard {
    fn drop(&mut self) {
        for id in self.ids.drain(..) {
            signal_hook::low_level::unregister(id);
        }
    }
}

/// Runs the interactive terminal dashboard event loop until user exit or termination signal.
pub fn run(config: Config) -> io::Result<()> {
    let mut collector = crate::collector(&config);
    let ebpf_enabled = config.ebpf;
    run_with_sampler(config, move || {
        let snapshot = collector.sample();
        let network = collector.network();
        let ebpf = if ebpf_enabled {
            Some(collector.ebpf(true))
        } else {
            None
        };
        (snapshot, Some(network), ebpf)
    })
}

pub(crate) fn run_with_sampler(
    config: Config,
    sample: impl FnMut() -> (
            Snapshot,
            Option<NetworkReport>,
            Option<lidb_core::ebpf::EbpfReport>,
        ) + Send
        + 'static,
) -> io::Result<()> {
    // Restore before the default panic hook prints; the guard also covers unwinding/errors.
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        restore_terminal();
        previous(info);
    }));
    let mut worker = Worker::start(sample, config.interval)?;
    let signals = SignalGuard::register()?;
    let guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut view = View {
        fixture: config.fixture,
        ..View::default()
    };
    loop {
        if signals.stop.load(Ordering::Relaxed) {
            break;
        }
        worker.check_collection()?;
        update_from_worker(&mut view, &worker)?;
        if worker.is_finished() {
            // The worker can reject a late batch after the check above.
            worker.check_collection()?;
            drop(guard);
            worker.shutdown()?;
            return Err(io::Error::other("collector stopped unexpectedly"));
        }
        terminal.draw(|frame| draw(frame, &mut view))?;
        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if view.handle_key(key) {
                    break;
                }
            }
        }
    }
    drop(guard);
    worker.shutdown()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lidb_core::{MetricObservation, MetricState, MetricValue, Snapshot, SnapshotMode, Unit};
    use ratatui::backend::TestBackend;
    use std::time::Instant;

    fn fixture() -> View {
        let mut snapshot = Snapshot::new(0, 100, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "memory.total.bytes",
                    "procfs/meminfo",
                    Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(0)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "pressure.cpu",
                    "procfs/pressure/cpu",
                    Unit::Percent,
                    0,
                    MetricState::Unsupported("not exposed — unavailable".into()),
                )
                .unwrap(),
            )
            .unwrap();
        View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 3,
            }),
            fixture: true,
            ..View::default()
        }
    }

    fn render(width: u16, height: u16, view: &mut View) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, view)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
    }

    #[test]
    fn wide_and_narrow_views_retain_source_state_and_fixture_label() {
        let mut view = fixture();
        for width in [120, 70, 40] {
            let output = render(width, 30, &mut view);
            assert!(output.contains("fixture"));
            assert!(output.contains("memory.total.bytes"));
            assert!(output.contains("procfs/meminfo"));
            assert!(output.contains("unsupported"));
            assert!(output.contains("bytes"));
            assert!(output.contains("age"));
        }
    }

    #[test]
    fn tiny_resize_pause_help_and_extreme_scroll_are_safe() {
        let mut view = fixture();
        view.paused = true;
        assert!(render(120, 30, &mut view).contains("PAUSED"));
        view.help = true;
        assert!(render(70, 30, &mut view).contains("sampling continues"));
        assert!(render(120, 30, &mut view).contains("8888888b"));
        assert!(!render(70, 30, &mut view).contains("8888888b"));
        for (width, height) in [(0, 0), (1, 1), (20, 4), (35, 7), (120, 30)] {
            let _ = render(width, height, &mut view);
        }
        view.scroll_by(isize::MAX);
        assert_eq!(view.scroll, 1);
        view.scroll_by(isize::MIN);
        assert_eq!(view.scroll, 0);
        assert!(render(25, 4, &mut view).contains("fixture"));
        assert!(render(35, 7, &mut view).contains("Terminal too small"));
        view.help = false;
        let minimum = render(40, 10, &mut view);
        assert!(minimum.contains("procfs/meminfo"));
        assert!(minimum.contains("bytes"));
        view.detail = true;
        view.scroll = 1;
        let detail = render(90, 20, &mut view);
        assert!(detail.contains("unsupported: not exposed — unavailable"));
        assert!(detail.contains("procfs/pressure/cpu"));
    }

    #[test]
    fn minimum_size_details_and_help_scroll_to_all_evidence() {
        let mut view = fixture();
        view.detail = true;
        view.scroll = 1;
        view.text_scroll = u16::MAX;
        let bottom = render(35, 10, &mut view);
        assert!(bottom.contains("source: procfs/pressure/cpu"));
        assert!(bottom.contains("observation:"));
        assert!(view.text_scroll > 0 && view.text_scroll < u16::MAX);
        view.scroll_by(-1);
        assert_eq!(view.text_scroll, 0);
        view.help = true;
        view.text_scroll = u16::MAX;
        assert!(render(35, 10, &mut view).contains("measurements."));
        assert!(view.text_scroll < u16::MAX);
        view.text_scroll = 0;
        assert!(render(35, 10, &mut view).contains("Ctrl-C: quit"));
    }

    #[test]
    fn narrow_detail_pages_do_not_skip_middle_failure_lines() {
        let mut snapshot = Snapshot::new(0, 0, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "network.docker0.rx.bytes_per_second",
                    "proc.net.dev",
                    Unit::BytesPerSecond,
                    0,
                    MetricState::TemporarilyUnavailable(
                        "rate requires a second successful observation".into(),
                    ),
                )
                .unwrap(),
            )
            .unwrap();
        let mut view = View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            detail: true,
            fixture: true,
            ..View::default()
        };
        let mut pages = render(35, 10, &mut view);
        assert_eq!(view.text_page_size, 4);
        loop {
            let previous = view.text_scroll;
            view.scroll_text_page(true);
            pages.push_str(&render(35, 10, &mut view));
            if view.text_scroll == previous {
                break;
            }
        }
        assert!(pages.contains("successful"));
        assert!(pages.contains("bytes_per_second"));
        assert!(pages.contains("source: proc.net.dev"));
        assert!(pages.contains("observation:"));
        view.scroll_text_page(false);
        assert!(view.text_scroll <= view.text_page_size);
    }

    #[test]
    fn cpu_memory_tab_renders_gauges_and_subsystems() {
        let mut view = fixture();
        view.tab = Tab::CpuMemory;
        for width in [120, 70] {
            let output = render(width, 30, &mut view);
            assert!(output.contains("Overall CPU Utilization"));
            assert!(output.contains("Physical Memory (RAM)"));
            assert!(output.contains("Swap Space"));
        }
        let narrow = render(40, 30, &mut view);
        assert!(narrow.contains("Overall CPU Utilization"));
        assert!(narrow.contains("Physical Memory (RAM)"));
        assert!(narrow.contains("Uptime"));
        assert!(narrow.contains("Load"));

        let minimum = render(35, 10, &mut view);
        assert!(minimum.contains("CPU"));
        assert!(minimum.contains("RAM"));
    }

    #[test]
    fn cpu_memory_tab_renders_fallback_labels_when_metrics_unavailable() {
        let mut snapshot = Snapshot::new(0, 100, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "memory.total.bytes",
                    "procfs/meminfo",
                    Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(16_000_000_000)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "memory.used.bytes",
                    "procfs/meminfo",
                    Unit::Bytes,
                    0,
                    MetricState::TemporarilyUnavailable("baseline required".into()),
                )
                .unwrap(),
            )
            .unwrap();
        let mut view = View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::CpuMemory,
            ..View::default()
        };
        let output = render(100, 30, &mut view);
        assert!(output.contains("RAM: used temporarily_unavailable"));
    }

    #[test]
    fn tab_navigation_cycles_correctly() {
        let tab = Tab::Metrics;
        assert_eq!(tab.next(), Tab::CpuMemory);
        assert_eq!(tab.next().next(), Tab::Network);
        assert_eq!(tab.next().next().next(), Tab::Ebpf);
        assert_eq!(tab.next().next().next().next(), Tab::Metrics);
        assert_eq!(tab.prev(), Tab::Ebpf);
        assert_eq!(tab.prev().prev(), Tab::Network);
        assert_eq!(tab.prev().prev().prev(), Tab::CpuMemory);
        assert_eq!(tab.prev().prev().prev().prev(), Tab::Metrics);
    }

    #[test]
    fn ebpf_tab_renders_disabled_and_unavailable_states_cleanly() {
        let mut view = fixture();
        view.tab = Tab::Ebpf;

        // When ebpf is None (not enabled via --ebpf)
        let out_disabled = render(100, 30, &mut view);
        assert!(out_disabled.contains("eBPF lifecycle tracing is off"));
        assert!(out_disabled.contains("--ebpf"));

        // When ebpf report is present but permission denied
        let mut report = EbpfReport::new(SnapshotMode::Fixture, 100);
        report.set_status(SourceAvailability::PermissionDenied(
            "Missing CAP_BPF".into(),
        ));
        view.update.as_mut().unwrap().ebpf = Some(report);
        let out_denied = render(100, 30, &mut view);
        assert!(out_denied.contains("Permission denied: Missing CAP_BPF"));
        assert!(out_denied.contains("CAP_BPF or CAP_SYS_ADMIN"));

        // When ebpf report is present but unsupported
        let mut report_unsupported = EbpfReport::new(SnapshotMode::Fixture, 100);
        report_unsupported.set_status(SourceAvailability::Unsupported("Kernel BTF missing".into()));
        view.update.as_mut().unwrap().ebpf = Some(report_unsupported);
        let out_unsupported = render(100, 30, &mut view);
        assert!(out_unsupported.contains("eBPF unsupported on this platform"));
        assert!(out_unsupported.contains("Kernel BTF missing"));
    }

    #[test]
    fn ebpf_tab_renders_events_and_transitions() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent};
        use lidb_core::network::SocketState;
        use std::net::{IpAddr, Ipv4Addr};

        let mut report = EbpfReport::new(SnapshotMode::Fixture, 500);
        report.set_status(SourceAvailability::Available);

        let event = EbpfLifecycleEvent::new(
            EbpfEventType::TcpConnect,
            123456789,
            4242,
            "curl",
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            45678,
            IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)),
            80,
        )
        .unwrap()
        .with_states(Some(SocketState::SynSent), Some(SocketState::Established))
        .with_round_trip_us(Some(12400));
        report.push_event(event);

        let mut view = fixture();
        view.tab = Tab::Ebpf;
        view.update.as_mut().unwrap().ebpf = Some(report);

        for width in [120, 85, 50] {
            let out = render(width, 30, &mut view);
            assert!(out.contains("eBPF Socket Lifecycle Status"));
            assert!(out.contains("Tracepoint: sock:inet_sock_set_state"));
            if width >= 85 {
                assert!(out.contains("curl [4242]"));
                assert!(out.contains("tcp_connect"));
                assert!(out.contains("syn_sent -> established"));
                assert!(out.contains("12.4ms"));
            }
            if width >= 120 {
                assert!(out.contains("192.168.1.10:45678"));
                assert!(out.contains("93.184.216.34:80"));
            }
        }

        // Small height test
        let small = render(80, 10, &mut view);
        assert!(small.contains("eBPF Lifecycle Overview"));
        assert!(small.contains("Events: 1"));
    }

    #[test]
    fn network_tab_renders_interfaces_routes_and_sockets() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkNamespace, NetworkReport, RouteRecord,
            SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report.set_namespace(Some(
            NetworkNamespace::new("host", Some(4026531992)).unwrap(),
        ));

        let iface = InterfaceRecord::new("eth0", InterfaceOperState::Up)
            .unwrap()
            .with_ifindex(2)
            .with_mtu(1500)
            .with_mac_address("00:15:5d:01:02:03")
            .unwrap()
            .with_flags(vec!["UP".into(), "BROADCAST".into(), "RUNNING".into()])
            .unwrap();
        net_report.push_interface(iface).unwrap();

        let route = RouteRecord::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0, "eth0")
            .unwrap()
            .with_gateway(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)))
            .unwrap();
        net_report.push_route(route).unwrap();

        let sock = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            80,
            SocketState::Listen,
        )
        .with_inode(12345);
        net_report.push_socket(sock).unwrap();

        let mut snapshot = Snapshot::new(0, 0, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.rx.bytes_per_second",
                    "proc.net.dev",
                    lidb_core::Unit::BytesPerSecond,
                    0,
                    MetricState::Available(MetricValue::Number(24_576.0)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.tx.bytes_per_second",
                    "proc.net.dev",
                    lidb_core::Unit::BytesPerSecond,
                    0,
                    MetricState::Available(MetricValue::Number(1_048_576.0)),
                )
                .unwrap(),
            )
            .unwrap();

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: Some(net_report),
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Network,
            fixture: true,
            ..View::default()
        };

        for width in [120, 85, 50] {
            let output = render(width, 30, &mut view);
            assert!(output.contains("Network Diagnostics Status"));
            assert!(output.contains("host"));
            assert!(output.contains("4026531992"));
            assert!(output.contains("eth0"));
            assert!(output.contains("12345"));
            assert!(output.contains("Sockets 1..1 of 1"));
            if width >= 85 {
                assert!(output.contains("24.0 KB/s"));
                assert!(output.contains("1.0 MB/s"));
            }
        }

        // Test small screen
        let small = render(40, 10, &mut view);
        assert!(small.contains("Network Overview"));
        assert!(small.contains("Ifaces: 1"));
        assert!(small.contains("Routes: 1"));
        assert!(small.contains("Sockets: 1"));
    }

    #[test]
    fn network_tab_scrolls_sockets_table() {
        use lidb_core::network::{
            NetworkReport, SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);

        for i in 0..25 {
            let sock = SocketRecord::new(
                SocketProtocol::Tcp,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                1000 + i as u16,
                SocketState::Listen,
            )
            .with_inode(50000 + i as u64);
            net_report.push_socket(sock).unwrap();
        }

        let mut view = View {
            update: Some(Update {
                snapshot: Snapshot::new(0, 0, SnapshotMode::Fixture),
                network: Some(net_report),
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Network,
            fixture: true,
            scroll: 0,
            ..View::default()
        };

        let top = render(100, 30, &mut view);
        assert!(top.contains("Sockets 1..8 of 25"));
        assert!(top.contains("50000"));
        assert!(!top.contains("50008"));

        // Scroll down to 10
        view.scroll = 10;
        let scrolled = render(100, 30, &mut view);
        assert!(scrolled.contains("Sockets 11..18 of 25"));
        assert!(scrolled.contains("50010"));
        assert!(!scrolled.contains("50000"));
    }

    #[test]
    fn network_and_ebpf_tabs_render_detail_modals() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent};
        use lidb_core::network::{
            NetworkNamespace, NetworkReport, SocketProtocol, SocketRecord, SocketState,
            SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        // 1. Network detail
        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report.set_namespace(Some(
            NetworkNamespace::new("container1", Some(4026532500)).unwrap(),
        ));
        let iface = lidb_core::network::InterfaceRecord::new(
            "eth0",
            lidb_core::network::InterfaceOperState::Up,
        )
        .unwrap()
        .with_mtu(1500);
        net_report.push_interface(iface).unwrap();

        let sock = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
            8080,
            SocketState::Established,
        )
        .with_remote(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 45678)
        .unwrap()
        .with_inode(98765);
        net_report.push_socket(sock).unwrap();

        let mut view = fixture();
        view.tab = Tab::Network;
        view.detail = true;
        view.update.as_mut().unwrap().network = Some(net_report);

        let net_detail = render(100, 25, &mut view);
        assert!(net_detail.contains("Socket detail | Enter returns"));
        assert!(net_detail.contains("Protocol: tcp"));
        assert!(net_detail.contains("Local Endpoint: 10.0.0.5:8080"));
        assert!(net_detail.contains("Remote Endpoint: 10.0.0.1:45678"));
        assert!(net_detail.contains("State: established"));
        assert!(net_detail.contains("Inode: 98765"));
        assert!(net_detail.contains("Network Namespace: container1 (inode: 4026532500)"));
        assert!(net_detail.contains("--- Network Interfaces Throughput & Errors ---"));
        assert!(net_detail.contains("eth0: state up"));

        // 2. eBPF detail
        let mut ebpf_report = EbpfReport::new(SnapshotMode::Fixture, 500);
        ebpf_report.set_status(SourceAvailability::Available);
        let event = EbpfLifecycleEvent::new(
            EbpfEventType::TcpConnect,
            999888777,
            5555,
            "nginx",
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
            80,
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 100)),
            52345,
        )
        .unwrap()
        .with_states(Some(SocketState::Listen), Some(SocketState::Established))
        .with_round_trip_us(Some(8500));
        ebpf_report.push_event(event);

        view.tab = Tab::Ebpf;
        view.update.as_mut().unwrap().ebpf = Some(ebpf_report);

        let ebpf_detail = render(100, 25, &mut view);
        assert!(ebpf_detail.contains("eBPF Event detail | Enter returns"));
        assert!(ebpf_detail.contains("Event: tcp_connect"));
        assert!(ebpf_detail.contains("Process: nginx [PID 5555]"));
        assert!(ebpf_detail.contains("Address Family: ipv4"));
        assert!(ebpf_detail.contains("Source Endpoint: 192.168.1.50:80"));
        assert!(ebpf_detail.contains("Destination Endpoint: 192.168.1.100:52345"));
        assert!(ebpf_detail.contains("State Transition: listen -> established"));
        assert!(ebpf_detail.contains("Round-Trip Latency: 8.5ms (8500 µs)"));
        assert!(ebpf_detail.contains("Tracepoint: sock:inet_sock_set_state"));
        assert!(ebpf_detail.contains("Timestamp: 999888777ns"));

        // 3. CpuMemory deep-dive detail
        view.tab = Tab::CpuMemory;
        let cpu_detail = render(100, 25, &mut view);
        assert!(cpu_detail.contains("CPU & Memory detail | Enter returns"));
        assert!(cpu_detail.contains("--- CPU Subsystem (/proc/stat) ---"));
        assert!(cpu_detail.contains("--- Memory Subsystem (/proc/meminfo) ---"));
        assert!(cpu_detail.contains("--- Swap Space (/proc/meminfo) ---"));
        assert!(cpu_detail
            .contains("--- System Activity & Pressure (/proc/loadavg & /proc/uptime) ---"));
    }

    #[test]
    fn format_uptime_duration_formats_correctly() {
        assert_eq!(format_uptime_duration(45.5), "45.5s");
        assert_eq!(format_uptime_duration(125.0), "2m 5s (125s)");
        assert_eq!(format_uptime_duration(3665.0), "1h 1m 5s (3665s)");
        assert_eq!(format_uptime_duration(187950.0), "2d 4h 12m 30s (187950s)");
        assert_eq!(format_uptime_duration(-5.0), "-");
        assert_eq!(format_uptime_duration(f64::NAN), "-");
    }

    #[test]
    fn cpu_memory_tab_renders_comprehensive_detail_modal() {
        let mut snapshot = Snapshot::new(123456789, 50, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "cpu.busy.percent",
                    "proc.stat",
                    Unit::Percent,
                    0,
                    MetricState::Available(MetricValue::Number(25.5)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "cpu.user.ticks",
                    "proc.stat",
                    Unit::Count,
                    0,
                    MetricState::Available(MetricValue::Integer(100000)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "memory.total.bytes",
                    "proc.meminfo",
                    Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(17_179_869_184)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "memory.used.bytes",
                    "proc.meminfo",
                    Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(8_589_934_592)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "uptime.seconds",
                    "proc.uptime",
                    Unit::Seconds,
                    0,
                    MetricState::Available(MetricValue::Number(187950.0)),
                )
                .unwrap(),
            )
            .unwrap();

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::CpuMemory,
            detail: true,
            ..View::default()
        };

        let detail = render(100, 30, &mut view);
        assert!(detail.contains("CPU & Memory detail | Enter returns"));
        assert!(detail.contains("CPU Busy: 25.50"));
        assert!(detail.contains("Ticks: user 100000"));
        assert!(detail.contains("Total: 16.00 GiB (17179869184 B)"));
        assert!(detail.contains("Used: 8.00 GiB (8589934592 B) [50%]"));
        assert!(detail.contains("System Uptime: 2d 4h 12m 30s (187950s)"));
        assert!(detail.contains("Collector Monotonic: 123456789ns"));
    }

    #[test]
    fn network_tab_renders_interface_detail_modal_when_sockets_empty() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkNamespace, NetworkReport,
            SourceAvailability,
        };

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report.set_namespace(Some(
            NetworkNamespace::new("container2", Some(4026532800)).unwrap(),
        ));

        let iface = InterfaceRecord::new("eth0", InterfaceOperState::Up)
            .unwrap()
            .with_ifindex(2)
            .with_mtu(9000)
            .with_mac_address("aa:bb:cc:dd:ee:ff")
            .unwrap()
            .with_speed_mbps(10000)
            .with_flags(vec!["UP".into(), "RUNNING".into()])
            .unwrap();
        net_report.push_interface(iface).unwrap();

        let mut snapshot = Snapshot::new(0, 0, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.rx.bytes_per_second",
                    "proc.net.dev",
                    lidb_core::Unit::BytesPerSecond,
                    0,
                    MetricState::Available(MetricValue::Number(52_428_800.0)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.tx.bytes_per_second",
                    "proc.net.dev",
                    lidb_core::Unit::BytesPerSecond,
                    0,
                    MetricState::Available(MetricValue::Number(104_857_600.0)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.rx.bytes",
                    "proc.net.dev",
                    lidb_core::Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(100_000_000)),
                )
                .unwrap(),
            )
            .unwrap();
        snapshot
            .push(
                MetricObservation::new(
                    "network.eth0.tx.bytes",
                    "proc.net.dev",
                    lidb_core::Unit::Bytes,
                    0,
                    MetricState::Available(MetricValue::Integer(200_000_000)),
                )
                .unwrap(),
            )
            .unwrap();

        let mut view = fixture();
        view.tab = Tab::Network;
        view.detail = true;
        view.update = Some(Update {
            snapshot,
            network: Some(net_report),
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });

        let output = render(100, 25, &mut view);
        assert!(output.contains("Socket detail | Enter returns"));
        assert!(output.contains("Interface: eth0"));
        assert!(output.contains("State: up"));
        assert!(output.contains("MTU: 9000"));
        assert!(output.contains("MAC: aa:bb:cc:dd:ee:ff"));
        assert!(output.contains("Speed: 10000 Mbps"));
        assert!(output.contains("<UP,RUNNING>"));
        assert!(output.contains("RX Rate: 50.0 MB/s"));
        assert!(output.contains("TX Rate: 100.0 MB/s"));
        assert!(output.contains("total: 100000000 B"));
        assert!(output.contains("total: 200000000 B"));
        assert!(output.contains("Network Namespace: container2 (inode: 4026532800)"));
    }

    #[test]
    fn format_rate_value_formats_rates_cleanly() {
        assert_eq!(format_rate_value(0.0), "0 B/s");
        assert_eq!(format_rate_value(500.0), "500 B/s");
        assert_eq!(format_rate_value(1024.0), "1.0 KB/s");
        assert_eq!(format_rate_value(2048.0), "2.0 KB/s");
        assert_eq!(format_rate_value(1_048_576.0), "1.0 MB/s");
        assert_eq!(format_rate_value(1_572_864.0), "1.5 MB/s");
        assert_eq!(format_rate_value(1_073_741_824.0), "1.0 GB/s");
        assert_eq!(format_rate_value(-10.0), "-");
        assert_eq!(format_rate_value(f64::NAN), "-");
        assert_eq!(format_rate_value(f64::INFINITY), "-");
    }

    #[test]
    fn bounded_history_ring_caps_at_max_and_steps_correctly() {
        let mut view = View {
            fixture: true,
            ..View::default()
        };

        // Push 130 updates, each with monotonic_ns = i
        for i in 0u64..130 {
            let mut snapshot = Snapshot::new(i, 10, SnapshotMode::Fixture);
            snapshot
                .push(
                    MetricObservation::new(
                        "sample.id",
                        "procfs/stat",
                        Unit::Count,
                        i,
                        MetricState::Available(MetricValue::Integer(i)),
                    )
                    .unwrap(),
                )
                .unwrap();
            view.push_update(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            });
        }

        // Must be capped at MAX_VIEW_HISTORY (120)
        assert_eq!(view.history.len(), MAX_VIEW_HISTORY);
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 129);
        assert_eq!(view.history_cursor, None);
        assert!(!view.paused);

        // Step back once: should pause and show sample 128
        view.step_history_back();
        assert!(view.paused);
        assert_eq!(view.history_cursor, Some(1));
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 128);

        // Render header and verify history indicator
        let output = render(120, 30, &mut view);
        assert!(output.contains("PAUSED [-1/120]"));

        // Step back 10 more times
        for _ in 0..10 {
            view.step_history_back();
        }
        assert_eq!(view.history_cursor, Some(11));
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 118);

        // Step forward 5 times
        for _ in 0..5 {
            view.step_history_forward();
        }
        assert_eq!(view.history_cursor, Some(6));
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 123);

        // Unpause: snap back to latest
        view.paused = false;
        view.history_cursor = None;
        view.update = view.history.back().cloned();
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 129);
        assert!(!render(120, 30, &mut view).contains("PAUSED"));
    }

    #[test]
    fn tab_aware_scroll_by_bounds_against_active_tab_items() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent, EbpfReport};
        use lidb_core::network::{
            NetworkReport, SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut snapshot = Snapshot::new(100, 10, SnapshotMode::Fixture);
        for i in 0..3 {
            snapshot
                .push(
                    MetricObservation::new(
                        format!("metric.{i}"),
                        "proc.test",
                        Unit::Count,
                        0,
                        MetricState::Available(MetricValue::Integer(i as u64)),
                    )
                    .unwrap(),
                )
                .unwrap();
        }

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_sockets_status(SourceAvailability::Available);
        for i in 0..15 {
            let sock = SocketRecord::new(
                SocketProtocol::Tcp,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                2000 + i as u16,
                SocketState::Listen,
            );
            net_report.push_socket(sock).unwrap();
        }

        let mut ebpf_report = EbpfReport::new(SnapshotMode::Fixture, 500);
        ebpf_report.set_status(SourceAvailability::Available);
        for i in 0..6 {
            let event = EbpfLifecycleEvent::new(
                EbpfEventType::TcpConnect,
                1000 + i as u64,
                100 + i as u32,
                "app",
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
                80,
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)),
                5000 + i as u16,
            )
            .unwrap();
            ebpf_report.push_event(event);
        }

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: Some(net_report),
                ebpf: Some(ebpf_report),
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Metrics,
            ..View::default()
        };

        // 1. Tab::Metrics has 3 metrics (max index = 2)
        view.scroll_by(10);
        assert_eq!(view.scroll, 2);
        view.scroll_by(-1);
        assert_eq!(view.scroll, 1);

        // 2. Tab::Network has 15 sockets (max index = 14)
        view.tab = Tab::Network;
        view.scroll = 0;
        view.scroll_by(8);
        assert_eq!(view.scroll, 8);
        view.scroll_by(20);
        assert_eq!(view.scroll, 14);

        // 3. Tab::Ebpf has 6 events (max index = 5)
        view.tab = Tab::Ebpf;
        view.scroll = 0;
        view.scroll_by(4);
        assert_eq!(view.scroll, 4);
        view.scroll_by(10);
        assert_eq!(view.scroll, 5);
    }

    #[test]
    fn network_tab_detail_modal_renders_complete_routes_and_diagnostics() {
        use lidb_core::network::{
            InterfaceRecord, NetworkNamespace, NetworkReport, RouteRecord, SocketProtocol,
            SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_namespace(Some(
            NetworkNamespace::new("corp-vpn", Some(4026533000)).unwrap(),
        ));

        let iface = InterfaceRecord::new("wg0", lidb_core::network::InterfaceOperState::Up)
            .unwrap()
            .with_mtu(1420);
        net_report.push_interface(iface).unwrap();

        let route1 = RouteRecord::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)), 8, "wg0")
            .unwrap()
            .with_gateway(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
            .unwrap()
            .with_metric(50);
        let route2 = RouteRecord::new(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), 0, "eth0").unwrap();
        net_report.push_route(route1).unwrap();
        net_report.push_route(route2).unwrap();

        let sock = SocketRecord::new(
            SocketProtocol::Udp,
            IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
            51820,
            SocketState::Closed,
        );
        net_report.push_socket(sock).unwrap();

        let mut view = fixture();
        view.tab = Tab::Network;
        view.detail = true;
        view.update.as_mut().unwrap().network = Some(net_report);

        let output = render(110, 30, &mut view);
        assert!(output.contains("Socket detail | Enter returns"));
        assert!(output.contains("--- Selected Socket [1/1] ---"));
        assert!(output.contains("Protocol: udp"));
        assert!(output.contains("Local Endpoint: 0.0.0.0:51820"));
        assert!(output.contains("--- Network Interfaces Throughput & Errors ---"));
        assert!(output.contains("Interface: wg0"));
        assert!(output.contains("MTU: 1420"));
        assert!(output.contains("--- Active Routing Table (2 routes) ---"));
        assert!(output.contains("10.0.0.0/8 via 10.0.0.1 dev wg0 metric 50 (ipv4)"));
        assert!(output.contains("0.0.0.0/0 via direct / on-link dev eth0 metric - (ipv4)"));
        assert!(output.contains("--- Diagnostics Status & Namespace Attribution ---"));
        assert!(output.contains("Network Namespace: corp-vpn (inode: 4026533000)"));
    }

    #[test]
    fn detail_modal_text_scrolling_and_paging_behavior() {
        let mut view = fixture();
        view.detail = true;
        view.text_scroll = 0;
        view.text_page_size = 10;

        // Line-by-line scrolling
        view.text_scroll = view.text_scroll.saturating_add(1);
        assert_eq!(view.text_scroll, 1);
        view.text_scroll = view.text_scroll.saturating_add(1);
        assert_eq!(view.text_scroll, 2);
        view.text_scroll = view.text_scroll.saturating_sub(1);
        assert_eq!(view.text_scroll, 1);

        // Page scroll
        view.scroll_text_page(true);
        assert_eq!(view.text_scroll, 11);
        view.scroll_text_page(false);
        assert_eq!(view.text_scroll, 1);

        // Home and End text scrolling
        view.text_scroll = u16::MAX;
        assert_eq!(view.text_scroll, u16::MAX);
        view.text_scroll = 0;
        assert_eq!(view.text_scroll, 0);
    }

    #[test]
    fn filter_matching_metrics_sockets_and_ebpf_events() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent};
        use lidb_core::network::{SocketProtocol, SocketRecord, SocketState};
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

        // 1. Metric matching
        let metric = MetricObservation::new(
            "memory.active.bytes",
            "procfs/meminfo",
            Unit::Bytes,
            0,
            MetricState::Available(MetricValue::Integer(12345)),
        )
        .unwrap();

        assert!(filter_matches_metric(&metric, "memory"));
        assert!(filter_matches_metric(&metric, "ACTIVE"));
        assert!(filter_matches_metric(&metric, "meminfo"));
        assert!(filter_matches_metric(&metric, "bytes"));
        assert!(!filter_matches_metric(&metric, "cpu"));

        // 2. Socket matching (IPv4, endpoints, family, IPv6 bracketed endpoints)
        let sock = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            8080,
            SocketState::Listen,
        )
        .with_inode(99999);

        assert!(filter_matches_socket(&sock, "tcp"));
        assert!(filter_matches_socket(&sock, "TCP"));
        assert!(filter_matches_socket(&sock, "ipv4"));
        assert!(filter_matches_socket(&sock, "8080"));
        assert!(filter_matches_socket(&sock, ":8080"));
        assert!(filter_matches_socket(&sock, "127.0.0.1"));
        assert!(filter_matches_socket(&sock, "127.0.0.1:8080"));
        assert!(filter_matches_socket(&sock, "listen"));
        assert!(filter_matches_socket(&sock, "99999"));
        assert!(!filter_matches_socket(&sock, "udp"));
        assert!(!filter_matches_socket(&sock, "ipv6"));

        let sock_v6 = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            8443,
            SocketState::Listen,
        );
        assert!(filter_matches_socket(&sock_v6, "ipv6"));
        assert!(filter_matches_socket(&sock_v6, "[::1]:8443"));

        // 3. eBPF event matching (IPv4 & IPv6 endpoints, family, states, comm, pid)
        let event = EbpfLifecycleEvent::new(
            EbpfEventType::TcpClose,
            500000,
            1337,
            "nginx",
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)),
            443,
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
            54321,
        )
        .unwrap()
        .with_states(Some(SocketState::Established), Some(SocketState::Closed));

        assert!(filter_matches_ebpf(&event, "nginx"));
        assert!(filter_matches_ebpf(&event, "1337"));
        assert!(filter_matches_ebpf(&event, "tcp_close"));
        assert!(filter_matches_ebpf(&event, "ipv4"));
        assert!(filter_matches_ebpf(&event, "443"));
        assert!(filter_matches_ebpf(&event, "10.0.0.2:443"));
        assert!(filter_matches_ebpf(&event, "192.168.1.50"));
        assert!(filter_matches_ebpf(&event, "192.168.1.50:54321"));
        assert!(filter_matches_ebpf(&event, "established"));
        assert!(filter_matches_ebpf(&event, "closed"));
        assert!(!filter_matches_ebpf(&event, "redis"));

        let event_v6 = EbpfLifecycleEvent::new(
            EbpfEventType::TcpConnect,
            600000,
            4242,
            "curl",
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            8443,
            IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
            443,
        )
        .unwrap();
        assert!(filter_matches_ebpf(&event_v6, "ipv6"));
        assert!(filter_matches_ebpf(&event_v6, "[::1]:8443"));
        assert!(filter_matches_ebpf(&event_v6, "[2001:db8::1]:443"));

        // 4. Disk I/O row matching (device name, dotted name, formatted/raw rates & bytes, reasons)
        let nvme_read_rate = MetricObservation::new(
            "disk.nvme0n1.read.bytes_per_second",
            "proc.diskstats",
            Unit::BytesPerSecond,
            100,
            MetricState::Available(MetricValue::Number(52_428_800.0)),
        )
        .unwrap();
        let nvme_read_bytes = MetricObservation::new(
            "disk.nvme0n1.read.bytes",
            "proc.diskstats",
            Unit::Bytes,
            100,
            MetricState::Available(MetricValue::Integer(1_073_741_824)),
        )
        .unwrap();
        let disk_row = DiskIoRow {
            device: "nvme0n1",
            read_rate: Some(&nvme_read_rate),
            write_rate: None,
            read_bytes: Some(&nvme_read_bytes),
            write_bytes: None,
        };
        assert!(filter_matches_disk(&disk_row, "NVME"));
        assert!(filter_matches_disk(&disk_row, "nvme0n1"));
        assert!(filter_matches_disk(&disk_row, "50.0 MB/s"));
        assert!(filter_matches_disk(&disk_row, "1.0 GiB"));
        assert!(filter_matches_disk(&disk_row, "1073741824"));
        assert!(!filter_matches_disk(&disk_row, "zram0"));

        let awaiting_rate = MetricObservation::new(
            "disk.loop.0.read.bytes_per_second",
            "proc.diskstats",
            Unit::BytesPerSecond,
            100,
            MetricState::TemporarilyUnavailable(
                "rate requires a second successful observation".into(),
            ),
        )
        .unwrap();
        let loop_row = DiskIoRow {
            device: "loop.0",
            read_rate: Some(&awaiting_rate),
            write_rate: None,
            read_bytes: None,
            write_bytes: None,
        };
        assert!(filter_matches_disk(&loop_row, "loop.0"));
        assert!(filter_matches_disk(&loop_row, "rate requires"));
        assert!(!filter_matches_disk(&loop_row, "nvme"));

        // 5. Interface matching (name, oper_state, MAC, MTU, speed, flags, RX/TX rates)
        use lidb_core::network::{AddressFamily, InterfaceOperState, InterfaceRecord, RouteRecord};
        let iface = InterfaceRecord::new("eth0", InterfaceOperState::Up)
            .unwrap()
            .with_mtu(1500)
            .with_mac_address("aa:bb:cc:dd:ee:ff")
            .unwrap()
            .with_speed_mbps(1000)
            .with_flags(vec!["UP".into(), "BROADCAST".into()])
            .unwrap();
        let mut net_snap = Snapshot::new(0, 10, SnapshotMode::Fixture);
        net_snap
            .push(
                MetricObservation::new(
                    "network.eth0.rx.bytes_per_second",
                    "proc.net.dev",
                    Unit::BytesPerSecond,
                    0,
                    MetricState::Available(MetricValue::Number(2_097_152.0)),
                )
                .unwrap(),
            )
            .unwrap();
        assert!(filter_matches_interface(&iface, Some(&net_snap), "ETH0"));
        assert!(filter_matches_interface(&iface, Some(&net_snap), "up"));
        assert!(filter_matches_interface(
            &iface,
            Some(&net_snap),
            "aa:bb:cc"
        ));
        assert!(filter_matches_interface(&iface, Some(&net_snap), "1500"));
        assert!(filter_matches_interface(
            &iface,
            Some(&net_snap),
            "1000 mbps"
        ));
        assert!(filter_matches_interface(
            &iface,
            Some(&net_snap),
            "broadcast"
        ));
        assert!(filter_matches_interface(
            &iface,
            Some(&net_snap),
            "2.0 MB/s"
        ));
        assert!(!filter_matches_interface(&iface, Some(&net_snap), "wg0"));

        // 6. Route matching (destination CIDR, gateway, direct/on-link, interface, family, metric, source prefix)
        let route_gw = RouteRecord::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)), 8, "wg0")
            .unwrap()
            .with_gateway(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
            .unwrap()
            .with_metric(50)
            .with_source_prefix(IpAddr::V4(Ipv4Addr::new(10, 1, 0, 0)), 16)
            .unwrap();
        assert_eq!(route_gw.family(), AddressFamily::Ipv4);
        assert!(filter_matches_route(&route_gw, "10.0.0.0/8"));
        assert!(filter_matches_route(&route_gw, "10.0.0.1"));
        assert!(filter_matches_route(&route_gw, "WG0"));
        assert!(filter_matches_route(&route_gw, "ipv4"));
        assert!(filter_matches_route(&route_gw, "50"));
        assert!(filter_matches_route(&route_gw, "10.1.0.0/16"));
        assert!(!filter_matches_route(&route_gw, "on-link"));

        let route_direct = RouteRecord::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 128, "lo").unwrap();
        assert!(filter_matches_route(&route_direct, "ipv6"));
        assert!(filter_matches_route(&route_direct, "::1/128"));
        assert!(filter_matches_route(&route_direct, "on-link"));
        assert!(!filter_matches_route(&route_direct, "eth0"));
    }

    #[test]
    fn scroll_by_clamps_dynamically_against_filtered_results() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent, EbpfReport};
        use lidb_core::network::{
            NetworkReport, SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut snapshot = Snapshot::new(0, 0, SnapshotMode::Fixture);
        for i in 0..10 {
            let name = if i < 3 {
                format!("cpu.core{i}.usage")
            } else {
                format!("disk.sda{i}.bytes")
            };
            snapshot
                .push(
                    MetricObservation::new(
                        name,
                        "procfs",
                        Unit::Count,
                        0,
                        MetricState::Available(MetricValue::Integer(i as u64)),
                    )
                    .unwrap(),
                )
                .unwrap();
        }

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        for port in [80, 443, 8080, 9000, 9090] {
            let sock = SocketRecord::new(
                SocketProtocol::Tcp,
                IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
                port,
                SocketState::Listen,
            );
            net_report.push_socket(sock).unwrap();
        }

        let mut ebpf_report = EbpfReport::new(SnapshotMode::Fixture, 500);
        ebpf_report.set_status(SourceAvailability::Available);
        for (idx, comm) in ["nginx", "nginx", "nginx", "sshd", "sshd"]
            .iter()
            .enumerate()
        {
            let event = EbpfLifecycleEvent::new(
                EbpfEventType::TcpConnect,
                1000 + idx as u64,
                2000 + idx as u32,
                *comm,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                1000 + idx as u16,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)),
                443,
            )
            .unwrap();
            ebpf_report.push_event(event);
        }

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: Some(net_report),
                ebpf: Some(ebpf_report),
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Metrics,
            ..View::default()
        };

        // Without filter: 10 metrics (max index = 9)
        view.scroll_by(50);
        assert_eq!(view.scroll, 9);

        // Filter for "cpu": only 3 metrics match (max index = 2).
        // Verify Up from stale large scroll clamps to max (2) before decrementing to 1.
        view.filter = "cpu".to_string();
        view.scroll = 10;
        view.scroll_by(-1);
        assert_eq!(view.scroll, 1);
        view.scroll_by(50);
        assert_eq!(view.scroll, 2);

        // Zero matches clamps scroll to 0.
        view.filter = "nonexistent".to_string();
        view.scroll_by(10);
        assert_eq!(view.scroll, 0);

        // Switch to Tab::Network with filter "80" (matches 80 and 8080 => 2 sockets, max index = 1)
        view.tab = Tab::Network;
        view.filter = "80".to_string();
        view.scroll = 0;
        view.scroll_by(50);
        assert_eq!(view.scroll, 1);

        // Clear filter on Network tab: all 5 sockets (max index = 4)
        view.filter.clear();
        view.scroll_by(50);
        assert_eq!(view.scroll, 4);

        // Switch to Tab::Ebpf: 5 events total (max index = 4), filter "nginx" leaves 3 (max index = 2)
        view.tab = Tab::Ebpf;
        view.scroll = 0;
        view.scroll_by(50);
        assert_eq!(view.scroll, 4);
        view.filter = "nginx".to_string();
        view.scroll_by(-1);
        assert_eq!(view.scroll, 1);
    }

    #[test]
    fn handle_key_search_and_filter_state_machine() {
        use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

        let press = |code: KeyCode| KeyEvent::new(code, KeyModifiers::NONE);
        let with_mods = |code: KeyCode, modifiers: KeyModifiers| KeyEvent::new(code, modifiers);

        let mut view = fixture();
        view.tab = Tab::Metrics;

        // Ignore key release events.
        let release_q = KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        };
        assert!(!view.handle_key(release_q));

        // '/' opens search prompt on Metrics tab.
        assert!(!view.handle_key(press(KeyCode::Char('/'))));
        assert!(view.filtering);

        // Append printable characters, ignore control/alt modifiers and control chars.
        assert!(!view.handle_key(press(KeyCode::Char('M'))));
        assert!(!view.handle_key(press(KeyCode::Char('e'))));
        assert!(!view.handle_key(press(KeyCode::Char('m'))));
        assert!(!view.handle_key(with_mods(KeyCode::Char('x'), KeyModifiers::CONTROL)));
        assert!(!view.handle_key(with_mods(KeyCode::Char('y'), KeyModifiers::ALT)));
        assert!(!view.handle_key(press(KeyCode::Char('\n'))));
        assert_eq!(view.filter, "Mem");

        // Backspace removes one character; Enter applies and trims/normalizes.
        assert!(!view.handle_key(press(KeyCode::Backspace)));
        assert_eq!(view.filter, "Me");
        assert!(!view.handle_key(press(KeyCode::Char('m'))));
        assert!(!view.handle_key(press(KeyCode::Enter)));
        assert!(!view.filtering);
        assert!(view.is_filtered());
        assert_eq!(view.filter_display(), Some("Mem"));

        // Max length cap enforced at MAX_FILTER_LEN.
        assert!(!view.handle_key(press(KeyCode::Char('/'))));
        view.filter.clear();
        for _ in 0..(MAX_FILTER_LEN + 20) {
            assert!(!view.handle_key(press(KeyCode::Char('a'))));
        }
        assert_eq!(view.filter.chars().count(), MAX_FILTER_LEN);

        // Esc in prompt mode cancels prompt and clears filter without quitting.
        assert!(!view.handle_key(press(KeyCode::Esc)));
        assert!(!view.filtering);
        assert!(!view.is_filtered());

        // Whitespace-only input normalizes to empty filter on Enter.
        assert!(!view.handle_key(press(KeyCode::Char('/'))));
        assert!(!view.handle_key(press(KeyCode::Char(' '))));
        assert!(!view.handle_key(press(KeyCode::Char(' '))));
        assert_eq!(view.filter_display(), None);
        assert!(!view.is_filtered());
        assert!(!view.handle_key(press(KeyCode::Enter)));
        assert!(!view.filtering);
        assert!(view.filter.is_empty());

        // Esc outside prompt clears an active filter first before quitting.
        view.filter = "mem".to_string();
        assert!(!view.handle_key(press(KeyCode::Esc)));
        assert!(!view.is_filtered());
        assert!(view.handle_key(press(KeyCode::Esc)));

        // 'c' clears active filter even when Help or Detail modals are open.
        view.filter = "tcp".to_string();
        view.detail = true;
        assert!(!view.handle_key(press(KeyCode::Char('c'))));
        assert!(!view.is_filtered());
        assert!(view.detail);

        view.detail = false;
        view.help = true;
        view.filter = "udp".to_string();
        assert!(!view.handle_key(press(KeyCode::Char('c'))));
        assert!(!view.is_filtered());
        assert!(view.help);

        // '/' is ignored when Help modal is open, and opens search on Tab::CpuMemory.
        assert!(!view.handle_key(press(KeyCode::Char('/'))));
        assert!(!view.filtering);
        view.help = false;
        view.tab = Tab::CpuMemory;
        assert!(!view.handle_key(press(KeyCode::Char('/'))));
        assert!(view.filtering);
        assert!(!view.handle_key(press(KeyCode::Esc)));
        assert!(!view.filtering);

        // Ctrl-C exits immediately even while typing inside search prompt.
        let mut quit_view = fixture();
        quit_view.tab = Tab::Metrics;
        assert!(!quit_view.handle_key(press(KeyCode::Char('/'))));
        assert!(quit_view.filtering);
        assert!(quit_view.handle_key(with_mods(KeyCode::Char('c'), KeyModifiers::CONTROL)));
    }

    #[test]
    fn tui_renders_search_prompt_and_filtered_tables_and_modals() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent, EbpfReport};
        use lidb_core::network::{
            NetworkReport, SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut view = fixture();

        // 1. Render active search prompt mode with original case preserved in display
        view.filtering = true;
        view.filter = "Mem".to_string();
        let prompt_out = render(100, 30, &mut view);
        assert!(prompt_out.contains("/Mem█"));
        assert!(prompt_out.contains("Enter: apply"));
        assert!(prompt_out.contains("Esc: cancel"));
        view.filtering = false;

        // 2. Render filtered metrics table (wide and narrow)
        let filtered_table = render(100, 30, &mut view);
        assert!(filtered_table.contains("[Filter: \"Mem\" (c to clear)]"));
        assert!(filtered_table.contains("memory.total.bytes"));
        assert!(!filtered_table.contains("pressure.cpu"));

        let narrow_filtered = render(70, 30, &mut view);
        assert!(narrow_filtered.contains("Metrics [Filter: \"Mem\""));
        assert!(narrow_filtered.contains("memory.total.bytes"));

        // 3. Render filtered metric detail modal preserving original filter case
        view.detail = true;
        let detail_out = render(100, 30, &mut view);
        assert!(detail_out.contains("Metric detail [Filter: \"Mem\"]"));
        assert!(detail_out.contains("memory.total.bytes"));

        // 4. Render Metrics filter matching 0 items (wide and narrow)
        view.filter = "nonexistent".to_string();
        let empty_detail = render(100, 30, &mut view);
        assert!(empty_detail.contains("No metrics match filter \"nonexistent\""));
        view.detail = false;
        let empty_table = render(100, 30, &mut view);
        assert!(empty_table.contains("No metrics match filter \"nonexistent\""));
        let narrow_empty = render(70, 30, &mut view);
        assert!(narrow_empty.contains("Metrics (0 of"));

        // 5. Network tab filtered rendering across Interfaces, Routes, and Sockets (wide, stacked narrow, compact, 0-match, detail modal)
        use lidb_core::network::{InterfaceOperState, InterfaceRecord, RouteRecord};
        view.tab = Tab::Network;
        view.filter = "WG0".to_string();
        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report
            .push_interface(
                InterfaceRecord::new("eth0", InterfaceOperState::Up)
                    .unwrap()
                    .with_mtu(1500),
            )
            .unwrap();
        net_report
            .push_interface(
                InterfaceRecord::new("wg0", InterfaceOperState::Up)
                    .unwrap()
                    .with_mtu(1420),
            )
            .unwrap();
        net_report
            .push_route(
                RouteRecord::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)), 8, "wg0")
                    .unwrap()
                    .with_gateway(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
                    .unwrap()
                    .with_metric(50),
            )
            .unwrap();
        net_report
            .push_route(RouteRecord::new(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), 0, "eth0").unwrap())
            .unwrap();
        let sock = SocketRecord::new(
            SocketProtocol::Udp,
            IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
            51820,
            SocketState::Closed,
        );
        let sock2 = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
            22,
            SocketState::Listen,
        );
        net_report.push_socket(sock).unwrap();
        net_report.push_socket(sock2).unwrap();
        view.update.as_mut().unwrap().network = Some(net_report);
        let rate_ts = view.update.as_ref().unwrap().snapshot.monotonic_ns();
        view.update
            .as_mut()
            .unwrap()
            .snapshot
            .push(
                MetricObservation::new(
                    "network.wg0.rx.bytes_per_second",
                    "proc.net.dev",
                    Unit::BytesPerSecond,
                    rate_ts,
                    MetricState::Available(MetricValue::Number(2_097_152.0)),
                )
                .unwrap(),
            )
            .unwrap();

        let wg_wide = render(120, 30, &mut view);
        assert!(wg_wide.contains("Interfaces (1) [Filter: \"WG0\" (1/2 matched)]"));
        assert!(wg_wide.contains("Routes (1) [Filter: \"WG0\" (1/2 matched)]"));
        assert!(wg_wide.contains("wg0"));
        assert!(wg_wide.contains("10.0.0.0/8"));
        assert!(wg_wide.contains("2.0 MB/s"));
        assert!(!wg_wide.contains("eth0"));
        assert!(!wg_wide.contains("0.0.0.0/0"));
        assert!(wg_wide.contains("No network sockets match filter \"WG0\""));

        let wg_stacked = render(70, 30, &mut view);
        assert!(wg_stacked.contains("Interfaces (1) [Filter: \"WG0\""));
        assert!(wg_stacked.contains("Routes (1) [Filter: \"WG0\""));

        let wg_compact = render(80, 10, &mut view);
        assert!(wg_compact.contains("Ifaces: 1/2 matching \"WG0\""));
        assert!(wg_compact.contains("Routes: 1/2 matching \"WG0\""));

        view.detail = true;
        let wg_detail = render(110, 45, &mut view);
        assert!(wg_detail
            .contains("--- Network Interfaces Throughput & Errors [1/2 matching \"WG0\"] ---"));
        assert!(wg_detail.contains("Interface: wg0"));
        assert!(!wg_detail.contains("Interface: eth0"));
        assert!(wg_detail.contains("--- Active Routing Table [1/2 matching \"WG0\"] ---"));
        assert!(wg_detail.contains("10.0.0.0/8"));
        assert!(!wg_detail.contains("0.0.0.0/0"));

        view.detail = false;
        view.filter = "51820".to_string();
        let net_out = render(100, 30, &mut view);
        assert!(net_out.contains("Sockets 1..1 of 1 [Filter: \"51820\" (1/2 matched)]"));
        assert!(net_out.contains("51820"));
        assert!(net_out.contains("No network interfaces match filter"));
        assert!(net_out.contains("\"51820\" (2 total)."));
        assert!(net_out.contains("No routes match filter \"51820\" (2 total)."));

        let net_compact = render(80, 10, &mut view);
        assert!(net_compact.contains("1/2 matching \"51820\""));

        view.detail = true;
        let net_detail = render(100, 30, &mut view);
        assert!(net_detail.contains("--- Selected Socket [1/1] [Filter: \"51820\"] ---"));
        assert!(net_detail.contains("0.0.0.0:51820"));
        assert!(net_detail
            .contains("No network interfaces match filter \"51820\" (2 total interfaces)"));
        assert!(net_detail.contains("No routes match filter \"51820\" (2 total routes)"));

        view.detail = false;
        view.filter = "no_such_socket".to_string();
        let net_empty = render(100, 30, &mut view);
        assert!(net_empty.contains("No network sockets match filter \"no_such_socket\""));

        // Narrow border-safe title fallback across Interfaces, Routes, and Sockets
        view.filter = "unmatched_long_network_query_string".to_string();
        let net_narrow_title = render(40, 30, &mut view);
        assert!(net_narrow_title.contains("Interfaces (0/2)"));
        assert!(net_narrow_title.contains("Routes (0/2)"));
        assert!(net_narrow_title.contains("Sockets (0/2)"));
        assert!(!net_narrow_title.contains("Interfaces (0 of 2) [Filter:"));

        // Empty collections with an active filter do not claim filter mismatches (0 vs 0/0)
        let saved_net = view.update.as_mut().unwrap().network.take();
        let empty_net_report = NetworkReport::new(200, 10, SnapshotMode::Fixture);
        view.update.as_mut().unwrap().network = Some(empty_net_report);
        view.filter = "wg0".to_string();
        let empty_net_out = render(100, 30, &mut view);
        assert!(empty_net_out.contains("Interfaces (0)"));
        assert!(empty_net_out.contains("Routes (0)"));
        assert!(empty_net_out.contains("Sockets (0)"));
        assert!(!empty_net_out.contains("No network sockets match filter"));
        let empty_net_compact = render(80, 10, &mut view);
        assert!(empty_net_compact.contains("Ifaces: 0 (disabled) │ Routes: 0 (disabled)"));
        assert!(empty_net_compact.contains("Sockets: 0 (disabled)"));
        view.detail = true;
        let empty_net_detail = render(100, 30, &mut view);
        assert!(empty_net_detail.contains("No network sockets or interfaces collected"));
        assert!(!empty_net_detail.contains("No network sockets match filter"));
        view.detail = false;
        view.update.as_mut().unwrap().network = saved_net;

        // 6. eBPF tab filtered rendering (table, compact, 0-match, detail modal)
        let mut ebpf_report = EbpfReport::new(SnapshotMode::Fixture, 500);
        ebpf_report.set_status(SourceAvailability::Available);
        let ev1 = EbpfLifecycleEvent::new(
            EbpfEventType::TcpConnect,
            1000,
            101,
            "nginx",
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            80,
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)),
            5001,
        )
        .unwrap();
        let ev2 = EbpfLifecycleEvent::new(
            EbpfEventType::TcpClose,
            2000,
            202,
            "sshd",
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            22,
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 3)),
            5002,
        )
        .unwrap();
        ebpf_report.push_event(ev1);
        ebpf_report.push_event(ev2);
        view.update.as_mut().unwrap().ebpf = Some(ebpf_report);

        view.tab = Tab::Ebpf;
        view.filter = "Nginx".to_string();
        let ebpf_out = render(120, 30, &mut view);
        assert!(ebpf_out.contains("nginx"));
        assert!(!ebpf_out.contains("sshd"));
        assert!(ebpf_out.contains("[Filter: \"Nginx\" (1/2 matched)]"));

        let ebpf_compact = render(80, 10, &mut view);
        assert!(ebpf_compact.contains("eBPF Lifecycle Overview"));
        assert!(ebpf_compact.contains("1/2 matching \"Nginx\""));

        view.detail = true;
        let ebpf_detail = render(100, 30, &mut view);
        assert!(ebpf_detail.contains("nginx"));
        assert!(ebpf_detail.contains("eBPF Event detail [Filter: \"Nginx\"]"));

        view.detail = false;
        view.filter = "no_such_event".to_string();
        let ebpf_empty = render(120, 30, &mut view);
        assert!(ebpf_empty.contains("No eBPF events match filter \"no_such_event\""));
        assert!(ebpf_empty.contains("Events (0 of 2) [Filter: \"no_such_event\"]"));
    }

    #[test]
    fn format_bytes_value_and_binary_scaling() {
        assert_eq!(format_bytes_value(0.0), "0 B");
        assert_eq!(format_bytes_value(-0.0), "0 B");
        assert_eq!(format_rate_value(-0.0), "0 B/s");
        assert_eq!(format_bytes_value(512.0), "512 B");
        assert_eq!(format_bytes_value(1024.0), "1.0 KiB");
        assert_eq!(format_bytes_value(1_048_576.0), "1.0 MiB");
        assert_eq!(format_bytes_value(2_147_483_648.0), "2.0 GiB");
        assert_eq!(format_bytes_value(2.0 * 1_099_511_627_776.0), "2.0 TiB");
        assert_eq!(format_rate_value(1_099_511_627_776.0), "1.0 TB/s");
        assert_eq!(format_bytes_value(-1.0), "-");
        assert_eq!(format_bytes_value(f64::NAN), "-");
        assert_eq!(format_bytes_value(f64::INFINITY), "-");
    }

    #[test]
    fn collect_disk_io_rows_handles_dotted_names_and_ignores_state() {
        let mut snapshot = Snapshot::new(0, 10, SnapshotMode::Fixture);
        for (name, unit, val) in [
            ("disk.state", Unit::Count, MetricValue::Integer(2)),
            (
                "disk.nvme0n1.read.bytes",
                Unit::Bytes,
                MetricValue::Integer(1_048_576),
            ),
            (
                "disk.nvme0n1.read.bytes_per_second",
                Unit::BytesPerSecond,
                MetricValue::Number(2048.0),
            ),
            (
                "disk.nvme0n1.write.bytes",
                Unit::Bytes,
                MetricValue::Integer(2_097_152),
            ),
            (
                "disk.nvme0n1.write.bytes_per_second",
                Unit::BytesPerSecond,
                MetricValue::Number(4096.0),
            ),
            (
                "disk.loop.0.read.bytes",
                Unit::Bytes,
                MetricValue::Integer(512),
            ),
            (
                "disk.loop.0.write.bytes",
                Unit::Bytes,
                MetricValue::Integer(0),
            ),
        ] {
            snapshot
                .push(
                    MetricObservation::new(
                        name,
                        "proc.diskstats",
                        unit,
                        0,
                        MetricState::Available(val),
                    )
                    .unwrap(),
                )
                .unwrap();
        }

        let rows = collect_disk_io_rows(&snapshot);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].device, "loop.0");
        assert!(rows[0].read_bytes.is_some());
        assert!(rows[0].read_rate.is_none());
        assert_eq!(rows[1].device, "nvme0n1");
        assert_eq!(
            rows[1].read_rate.map(format_metric_rate).as_deref(),
            Some("2.0 KB/s")
        );
        assert_eq!(
            rows[1].write_bytes.map(format_metric_bytes).as_deref(),
            Some("2.0 MiB")
        );
    }

    #[test]
    fn cpu_memory_tab_renders_disk_io_panel_scrolling_and_detail_modal() {
        let mut snapshot = Snapshot::new(500, 25, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "disk.state",
                    "proc.diskstats",
                    Unit::Count,
                    500,
                    MetricState::Available(MetricValue::Integer(4)),
                )
                .unwrap(),
            )
            .unwrap();
        for (dev, r_bps, w_bps, r_tot, w_tot) in [
            ("dm-0", 1_048_576.0, 524_288.0, 10_485_760, 5_242_880),
            ("loop.0", 0.0, 0.0, 4096, 0),
            (
                "nvme0n1",
                52_428_800.0,
                10_485_760.0,
                1_073_741_824,
                536_870_912,
            ),
            ("sda", 2048.0, 4096.0, 65536, 131_072),
        ] {
            for (suffix, unit, state) in [
                (
                    "read.bytes_per_second",
                    Unit::BytesPerSecond,
                    MetricState::Available(MetricValue::Number(r_bps)),
                ),
                (
                    "write.bytes_per_second",
                    Unit::BytesPerSecond,
                    MetricState::Available(MetricValue::Number(w_bps)),
                ),
                (
                    "read.bytes",
                    Unit::Bytes,
                    MetricState::Available(MetricValue::Integer(r_tot)),
                ),
                (
                    "write.bytes",
                    Unit::Bytes,
                    MetricState::Available(MetricValue::Integer(w_tot)),
                ),
            ] {
                snapshot
                    .push(
                        MetricObservation::new(
                            format!("disk.{dev}.{suffix}"),
                            "proc.diskstats",
                            unit,
                            500,
                            state,
                        )
                        .unwrap(),
                    )
                    .unwrap();
            }
        }

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::CpuMemory,
            fixture: true,
            ..View::default()
        };

        // 1. Wide layout (>= 19 body rows, width 120) renders full Disk I/O table
        let wide = render(120, 30, &mut view);
        assert!(wide.contains("Disk I/O (4 devices, /proc/diskstats)"));
        assert!(wide.contains("nvme0n1"));
        assert!(wide.contains("50.0 MB/s"));
        assert!(wide.contains("10.0 MB/s"));
        assert!(wide.contains("1.0 GiB"));
        assert!(wide.contains("512.0 MiB"));
        assert!(wide.contains("loop.0"));

        // 2. Narrow layout (< 70 width) and medium-short layout (height 20 => body 16)
        let narrow = render(50, 30, &mut view);
        assert!(narrow.contains("Disk I/O (4 devices, /proc/diskstats)"));
        assert!(narrow.contains("nvme0n1"));

        let narrow_40 = render(40, 30, &mut view);
        assert!(narrow_40.contains("Uptime"));
        assert!(narrow_40.contains("Disk I/O (4 devices"));

        let medium_short = render(100, 20, &mut view);
        assert!(medium_short.contains("Disk I/O (4 devices): dm-0 R 1.0 MB/s / W 512.0 KB/s"));

        // Narrow medium-height suppresses compact line that would wrap & clip mid-rate
        let narrow_compact = render(45, 20, &mut view);
        assert!(narrow_compact.contains("Uptime"));
        assert!(!narrow_compact.contains("dm-0 R 1.0 MB/s"));

        // 3. Tab::CpuMemory scrolling bounds cleanly against disk device count (4 => max 3)
        view.scroll = 1;
        let mid_scrolled = render(120, 24, &mut view);
        assert!(mid_scrolled.contains("Disk I/O 2..4 of 4 (/proc/diskstats)"));
        assert!(mid_scrolled.contains("loop.0"));
        assert!(!mid_scrolled.contains("dm-0"));

        view.scroll_by(10);
        assert_eq!(view.scroll, 3);
        let scrolled = render(120, 23, &mut view);
        assert!(scrolled.contains("Disk I/O 4..4 of 4 (/proc/diskstats)"));
        assert!(scrolled.contains("sda"));
        assert!(!scrolled.contains("dm-0"));
        view.scroll = 0;

        // 4. Detail modal shows Section 5 Block Devices / Disk I/O with human + exact bytes
        view.detail = true;
        view.text_scroll = 2;
        assert!(!view.handle_key(event::KeyEvent::from(KeyCode::Char('n'))));
        assert_eq!(view.text_scroll, 2);
        assert_eq!(view.scroll, 0);
        let detail_out = render(100, 60, &mut view);
        assert!(detail_out.contains("--- Block Devices / Disk I/O (/proc/diskstats) ---"));
        assert!(detail_out.contains("Source Status: available (4 devices)"));
        assert!(detail_out.contains("Device: nvme0n1"));
        assert!(detail_out.contains("Read Rate: 50.0 MB/s (total: 1.0 GiB (1073741824 B))"));
        assert!(detail_out.contains("Write Rate: 10.0 MB/s (total: 512.0 MiB (536870912 B))"));
        assert!(!detail_out.contains("n/p item"));
        view.text_scroll = 0;

        // 4b. Substring filtering on Tab 2 Disk I/O table, compact summary, scroll, and detail modal
        view.detail = false;
        view.filter = "NVMe".to_string();
        let filtered_wide = render(120, 30, &mut view);
        assert!(filtered_wide.contains("filter: \"NVMe\""));
        assert!(!filtered_wide.contains("(Tabs 1/3/4)"));
        assert!(filtered_wide.contains("[Filter: \"NVMe\" (1/4 matched)]"));
        assert!(filtered_wide.contains("nvme0n1"));
        assert!(!filtered_wide.contains("sda"));
        assert!(!filtered_wide.contains("dm-0"));

        let filtered_narrow = render(50, 30, &mut view);
        assert!(filtered_narrow.contains("Disk I/O (1/4) [Filter: \"NVMe\"]"));
        assert!(filtered_narrow.contains("nvme0n1"));

        view.scroll_by(10);
        assert_eq!(view.scroll, 0);

        // Border width off-by-two guard: 39-char compact filter title falls back at width 40 (inner 38)
        view.filter = "1073741824".to_string();
        let boundary = render(40, 30, &mut view);
        assert!(boundary.contains("Disk I/O (1/4)"));
        assert!(!boundary.contains("Disk I/O (1/4) [Filter:"));

        // Filtered multi-device scroll clamping from stale large scroll ("5" matches dm-0, nvme0n1, sda => 3 devices, max 2)
        view.filter = "5".to_string();
        view.scroll = 10;
        view.scroll_by(-1);
        assert_eq!(view.scroll, 1);
        view.scroll = 0;

        view.filter = "NVMe".to_string();
        let filtered_compact = render(100, 20, &mut view);
        assert!(filtered_compact
            .contains("Disk I/O (1/4 matching \"NVMe\"): nvme0n1 R 50.0 MB/s / W 10.0 MB/s"));

        view.detail = true;
        let filtered_detail = render(100, 60, &mut view);
        assert!(filtered_detail.contains("CPU & Memory detail [Filter: \"NVMe\"] | Enter returns"));
        assert!(filtered_detail.contains(
            "--- Block Devices / Disk I/O [1/4 matching \"NVMe\"] (/proc/diskstats) ---"
        ));
        assert!(filtered_detail.contains("Device: nvme0n1"));
        assert!(!filtered_detail.contains("Device: sda"));

        // Zero-match filter on Tab 2
        view.detail = false;
        view.filter = "zram99".to_string();
        let zero_wide = render(120, 30, &mut view);
        assert!(zero_wide.contains("Disk I/O (0 of 4) [Filter: \"zram99\"]"));
        assert!(zero_wide.contains("No block devices match filter \"zram99\" (4 total devices)"));

        let zero_compact = render(100, 20, &mut view);
        assert!(zero_compact.contains("Disk I/O: 0/4 matching \"zram99\""));

        view.detail = true;
        let zero_detail = render(100, 60, &mut view);
        assert!(zero_detail.contains("No block devices match filter \"zram99\" (4 total devices)"));

        view.filter.clear();
        view.detail = false;
        view.scroll = 0;

        // 5. Sample #1 awaiting rate baseline marks status truthfully (never zero!)
        let mut first_snap = Snapshot::new(100, 5, SnapshotMode::Fixture);
        first_snap
            .push(
                MetricObservation::new(
                    "disk.state",
                    "proc.diskstats",
                    Unit::Count,
                    100,
                    MetricState::Available(MetricValue::Integer(1)),
                )
                .unwrap(),
            )
            .unwrap();
        first_snap
            .push(
                MetricObservation::new(
                    "disk.sda.read.bytes_per_second",
                    "proc.diskstats",
                    Unit::BytesPerSecond,
                    100,
                    MetricState::TemporarilyUnavailable(
                        "rate requires a second successful observation".into(),
                    ),
                )
                .unwrap(),
            )
            .unwrap();
        first_snap
            .push(
                MetricObservation::new(
                    "disk.sda.read.bytes",
                    "proc.diskstats",
                    Unit::Bytes,
                    100,
                    MetricState::Available(MetricValue::Integer(4096)),
                )
                .unwrap(),
            )
            .unwrap();
        view.detail = false;
        view.update.as_mut().unwrap().snapshot = first_snap;
        let awaiting = render(110, 30, &mut view);
        assert!(awaiting.contains("Disk I/O (1 device, /proc/diskstats) [awaiting rate baseline]"));
        assert!(awaiting.contains("4.0 KiB"));
        let awaiting_narrow = render(50, 30, &mut view);
        assert!(awaiting_narrow.contains("Disk I/O (1 device) [baseline]"));
        view.detail = true;
        let awaiting_detail = render(110, 45, &mut view);
        assert!(awaiting_detail.contains("Source Status: available (1 device)"));
        assert!(awaiting_detail.contains("rate requires a second successful observation"));

        // 6. Rate counter reset / error surfaces clear status cue
        let mut rate_err_snap = Snapshot::new(150, 5, SnapshotMode::Fixture);
        rate_err_snap
            .push(
                MetricObservation::new(
                    "disk.state",
                    "proc.diskstats",
                    Unit::Count,
                    150,
                    MetricState::Available(MetricValue::Integer(1)),
                )
                .unwrap(),
            )
            .unwrap();
        rate_err_snap
            .push(
                MetricObservation::new(
                    "disk.sda.read.bytes_per_second",
                    "proc.diskstats",
                    Unit::BytesPerSecond,
                    150,
                    MetricState::Error("transfer counter decreased; baseline reset".into()),
                )
                .unwrap(),
            )
            .unwrap();
        view.detail = false;
        view.update.as_mut().unwrap().snapshot = rate_err_snap;
        let rate_err = render(100, 30, &mut view);
        assert!(rate_err.contains("[rate error]"));
        let rate_err_compact = render(100, 20, &mut view);
        assert!(rate_err_compact.contains("Disk I/O: 1 device (rate error)"));

        // 7. Unavailable / permission denied /proc/diskstats renders explicit reason cleanly
        let mut denied_snap = Snapshot::new(200, 5, SnapshotMode::Fixture);
        denied_snap
            .push(
                MetricObservation::new(
                    "disk.state",
                    "proc.diskstats",
                    Unit::Count,
                    200,
                    MetricState::PermissionDenied("diskstats access denied".into()),
                )
                .unwrap(),
            )
            .unwrap();
        view.detail = false;
        view.update.as_mut().unwrap().snapshot = denied_snap;
        let denied = render(100, 30, &mut view);
        assert!(denied.contains("Disk I/O permission_denied: diskstats access denied"));
        view.filter = "sda".to_string();
        let denied_filtered = render(100, 30, &mut view);
        assert!(denied_filtered.contains("Disk I/O permission_denied: diskstats access denied"));
        assert!(!denied_filtered.contains("0/0 matching"));
        view.filter.clear();
        view.detail = true;
        let denied_detail = render(100, 45, &mut view);
        assert!(denied_detail.contains("--- Block Devices / Disk I/O (/proc/diskstats) ---"));
        assert!(denied_detail.contains("Disk I/O permission_denied: diskstats access denied"));
        assert!(!denied_detail.contains("Source Status: permission_denied"));
    }

    #[test]
    fn format_interface_speed_and_error_drop_summary_handle_missing_and_nonzero_counts() {
        assert_eq!(format_interface_speed(None), "-");
        assert_eq!(format_interface_speed(Some(0)), "0M");
        assert_eq!(format_interface_speed(Some(100)), "100M");
        assert_eq!(format_interface_speed(Some(1000)), "1G");
        assert_eq!(format_interface_speed(Some(2500)), "2.5G");
        assert_eq!(format_interface_speed(Some(10_000)), "10G");
        assert_eq!(format_interface_speed(Some(1234)), "1234M");

        assert_eq!(
            interface_error_drop_summary("eth0", None),
            ("-".to_owned(), false)
        );

        let mut snap = Snapshot::new(0, 20, SnapshotMode::Fixture);
        assert_eq!(
            interface_error_drop_summary("eth0", Some(&snap)),
            ("-".to_owned(), false)
        );

        // Clean interface: all 4 counters 0 -> "0/0", has_issues = false
        for metric in [
            "network.eth0.rx.errors",
            "network.eth0.tx.errors",
            "network.eth0.rx.drops",
            "network.eth0.tx.drops",
        ] {
            snap.push(
                MetricObservation::new(
                    metric,
                    "proc.net.dev",
                    Unit::Count,
                    0,
                    MetricState::Available(MetricValue::Integer(0)),
                )
                .unwrap(),
            )
            .unwrap();
        }
        assert_eq!(
            interface_error_drop_summary("eth0", Some(&snap)),
            ("0/0".to_owned(), false)
        );

        // Degraded interface: summed RX+TX errors and drops
        for (metric, val) in [
            ("network.eth1.rx.errors", 2),
            ("network.eth1.tx.errors", 1),
            ("network.eth1.rx.drops", 7),
            ("network.eth1.tx.drops", 5),
        ] {
            snap.push(
                MetricObservation::new(
                    metric,
                    "proc.net.dev",
                    Unit::Count,
                    0,
                    MetricState::Available(MetricValue::Integer(val)),
                )
                .unwrap(),
            )
            .unwrap();
        }
        assert_eq!(
            interface_error_drop_summary("eth1", Some(&snap)),
            ("3/12".to_owned(), true)
        );

        // Unavailable pair never becomes 0; non-zero single direction retains "+" marker
        for (metric, state) in [
            (
                "network.wlan0.rx.errors",
                MetricState::Available(MetricValue::Integer(0)),
            ),
            (
                "network.wlan0.tx.errors",
                MetricState::PermissionDenied("denied".into()),
            ),
            (
                "network.wlan0.rx.drops",
                MetricState::TemporarilyUnavailable("missing".into()),
            ),
            (
                "network.wlan0.tx.drops",
                MetricState::TemporarilyUnavailable("missing".into()),
            ),
        ] {
            snap.push(
                MetricObservation::new(metric, "proc.net.dev", Unit::Count, 0, state).unwrap(),
            )
            .unwrap();
        }
        assert_eq!(
            interface_error_drop_summary("wlan0", Some(&snap)),
            ("-".to_owned(), false)
        );

        snap.push(
            MetricObservation::new(
                "network.tun0.rx.errors",
                "proc.net.dev",
                Unit::Count,
                0,
                MetricState::Available(MetricValue::Integer(4)),
            )
            .unwrap(),
        )
        .unwrap();
        snap.push(
            MetricObservation::new(
                "network.tun0.tx.errors",
                "proc.net.dev",
                Unit::Count,
                0,
                MetricState::TemporarilyUnavailable("missing".into()),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            interface_error_drop_summary("tun0", Some(&snap)),
            ("4+/-".to_owned(), true)
        );

        // Completely absent peer counters follow the exact same Rule R04 semantics
        snap.push(
            MetricObservation::new(
                "network.br0.rx.errors",
                "proc.net.dev",
                Unit::Count,
                0,
                MetricState::Available(MetricValue::Integer(0)),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            interface_error_drop_summary("br0", Some(&snap)),
            ("-".to_owned(), false)
        );
        snap.push(
            MetricObservation::new(
                "network.br0.rx.drops",
                "proc.net.dev",
                Unit::Count,
                0,
                MetricState::Available(MetricValue::Integer(6)),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            interface_error_drop_summary("br0", Some(&snap)),
            ("-/6+".to_owned(), true)
        );
    }

    #[test]
    fn network_tab_shows_speed_and_error_drop_columns_responsively() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkReport, SourceAvailability,
        };

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);

        net_report
            .push_interface(
                InterfaceRecord::new("eth0", InterfaceOperState::Up)
                    .unwrap()
                    .with_mtu(1500)
                    .with_speed_mbps(10_000),
            )
            .unwrap();
        net_report
            .push_interface(
                InterfaceRecord::new("wg0", InterfaceOperState::Unknown)
                    .unwrap()
                    .with_mtu(1420),
            )
            .unwrap();

        let mut snapshot = Snapshot::new(0, 20, SnapshotMode::Fixture);
        for (name, unit, state) in [
            (
                "network.eth0.rx.bytes_per_second",
                Unit::BytesPerSecond,
                MetricState::Available(MetricValue::Number(24_576.0)),
            ),
            (
                "network.eth0.tx.bytes_per_second",
                Unit::BytesPerSecond,
                MetricState::Available(MetricValue::Number(1_048_576.0)),
            ),
            (
                "network.eth0.rx.errors",
                Unit::Count,
                MetricState::Available(MetricValue::Integer(2)),
            ),
            (
                "network.eth0.tx.errors",
                Unit::Count,
                MetricState::Available(MetricValue::Integer(1)),
            ),
            (
                "network.eth0.rx.drops",
                Unit::Count,
                MetricState::Available(MetricValue::Integer(10)),
            ),
            (
                "network.eth0.tx.drops",
                Unit::Count,
                MetricState::Available(MetricValue::Integer(2)),
            ),
            (
                "network.wg0.rx.bytes_per_second",
                Unit::BytesPerSecond,
                MetricState::Available(MetricValue::Number(512.0)),
            ),
            (
                "network.wg0.tx.bytes_per_second",
                Unit::BytesPerSecond,
                MetricState::Available(MetricValue::Number(1024.0)),
            ),
        ] {
            snapshot
                .push(MetricObservation::new(name, "proc.net.dev", unit, 0, state).unwrap())
                .unwrap();
        }

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: Some(net_report),
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Network,
            fixture: true,
            ..View::default()
        };

        // Wide layout (160 cols -> iface_area = 80 >= 76): includes both Speed and Err/Drop
        let mut wide_term = Terminal::new(TestBackend::new(160, 30)).unwrap();
        wide_term.draw(|frame| draw(frame, &mut view)).unwrap();
        let buf = wide_term.backend().buffer();
        let wide_out: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(wide_out.contains("Speed"));
        assert!(wide_out.contains("Err/Drop"));
        assert!(wide_out.contains("10G"));
        assert!(wide_out.contains("3/12"));
        assert!(wide_out.contains("24.0 KB/s"));
        assert!(wide_out.contains("1.0 MB/s"));

        // Non-zero error/drop interface row uses BOLD modifier while clean wg0 row does not
        let rows: Vec<String> = buf
            .content
            .chunks(160)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect();
        let eth0_row_idx = rows.iter().position(|r| r.contains("eth0")).unwrap();
        let wg0_row_idx = rows.iter().position(|r| r.contains("wg0")).unwrap();
        let eth0_col = rows[eth0_row_idx].find("eth0").unwrap();
        let wg0_col = rows[wg0_row_idx].find("wg0").unwrap();
        assert!(buf.content[eth0_row_idx * 160 + eth0_col]
            .modifier
            .contains(Modifier::BOLD));
        assert!(!buf.content[wg0_row_idx * 160 + wg0_col]
            .modifier
            .contains(Modifier::BOLD));

        // Medium layout (120 cols -> iface_area = 60): includes Err/Drop & full "unknown" state without crowding Speed
        let med_out = render(120, 30, &mut view);
        assert!(med_out.contains("Err/Drop"));
        assert!(!med_out.contains("Speed"));
        assert!(med_out.contains("unknown"));
        assert!(med_out.contains("3/12"));
        assert!(med_out.contains("24.0 KB/s"));
        assert!(med_out.contains("1.0 MB/s"));

        // Narrow layout (85 cols -> iface_area = 42 < 60): preserves RX/TX throughput legibility
        let narrow_out = render(85, 30, &mut view);
        assert!(!narrow_out.contains("Err/Drop"));
        assert!(!narrow_out.contains("Speed"));
        assert!(narrow_out.contains("24.0 KB/s"));
        assert!(narrow_out.contains("1.0 MB/s"));

        // Filtering by compact link speed label ("10G") and Err/Drop ("3/12") matches eth0 and excludes wg0
        view.filter = "10g".to_string();
        let filtered_out = render(160, 30, &mut view);
        assert!(filtered_out.contains("eth0"));
        assert!(!filtered_out.contains("wg0"));
        assert!(filtered_out.contains("Interfaces (1) [Filter: \"10g\" (1/2 matched)]"));

        view.filter = "3/12".to_string();
        let filtered_err_drop = render(160, 30, &mut view);
        assert!(filtered_err_drop.contains("eth0"));
        assert!(!filtered_err_drop.contains("wg0"));
        assert!(filtered_err_drop.contains("Interfaces (1) [Filter: \"3/12\" (1/2 matched)]"));
    }

    #[test]
    fn network_panel_focus_and_independent_scrolling() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkReport, RouteRecord, SocketProtocol,
            SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);

        for i in 0..7u8 {
            net_report
                .push_interface(
                    InterfaceRecord::new(format!("nic{i}"), InterfaceOperState::Up)
                        .unwrap()
                        .with_mtu(1500),
                )
                .unwrap();
        }
        for i in 0..5u8 {
            net_report
                .push_route(
                    RouteRecord::new(
                        IpAddr::V4(Ipv4Addr::new(10, 0, i, 0)),
                        24,
                        format!("eth{i}"),
                    )
                    .unwrap(),
                )
                .unwrap();
        }
        for i in 0..4u16 {
            net_report
                .push_socket(SocketRecord::new(
                    SocketProtocol::Tcp,
                    IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                    8000 + i,
                    SocketState::Listen,
                ))
                .unwrap();
        }

        let mut view = View {
            update: Some(Update {
                snapshot: Snapshot::new(0, 10, SnapshotMode::Fixture),
                network: Some(net_report),
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Network,
            fixture: true,
            ..View::default()
        };

        let press = |code| event::KeyEvent::from(code);
        assert_eq!(view.network_panel, NetworkPanel::Sockets);

        // `s` / `S` cycles Network subpanels (`Sockets -> Interfaces -> Routes -> Sockets`)
        assert!(!view.handle_key(press(KeyCode::Char('s'))));
        assert_eq!(view.network_panel, NetworkPanel::Interfaces);
        assert!(!view.handle_key(press(KeyCode::Char('s'))));
        assert_eq!(view.network_panel, NetworkPanel::Routes);
        assert!(!view.handle_key(press(KeyCode::Char('s'))));
        assert_eq!(view.network_panel, NetworkPanel::Sockets);
        assert!(!view.handle_key(press(KeyCode::Char('S'))));
        assert_eq!(view.network_panel, NetworkPanel::Routes);
        assert!(!view.handle_key(press(KeyCode::Char('S'))));
        assert_eq!(view.network_panel, NetworkPanel::Interfaces);

        // Guards: `s` does not switch section in help/detail/filter or other tabs
        view.help = true;
        view.handle_key(press(KeyCode::Char('s')));
        assert_eq!(view.network_panel, NetworkPanel::Interfaces);
        view.help = false;
        view.detail = true;
        view.handle_key(press(KeyCode::Char('s')));
        assert_eq!(view.network_panel, NetworkPanel::Interfaces);
        view.detail = false;

        // Scroll Interfaces independently: 7 interfaces -> max index 6
        view.handle_key(press(KeyCode::Down));
        view.handle_key(press(KeyCode::Char('j')));
        assert_eq!(view.iface_scroll, 2);
        assert_eq!(view.route_scroll, 0);
        assert_eq!(view.scroll, 0);

        // Render 120x20: header=3, footer=1, body=16 -> summary=3, rows[1]=7 (iface_data_cap=4), rows[2]=6
        let mut term = Terminal::new(TestBackend::new(120, 20)).unwrap();
        term.draw(|frame| draw(frame, &mut view)).unwrap();
        let buf = term.backend().buffer();
        let rows: Vec<String> = buf
            .content
            .chunks(120)
            .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
            .collect();
        let out = rows.join("\n");
        assert!(out.contains("Focus[s]: Interfaces"));
        assert!(out.contains("s focus (Interfaces)"));
        assert!(out.contains("Interfaces 3..6 of 7 *"));
        assert!(out.contains("nic2"));
        assert!(out.contains("nic5"));
        assert!(!out.contains("nic0"));
        assert!(!out.contains("nic6"));

        // Focused Interfaces title uses BOLD modifier while unfocused Routes does not
        let panel_row_idx = rows
            .iter()
            .position(|r| r.contains("Interfaces 3..6 of 7 *"))
            .unwrap();
        let char_col = |line: &str, pat: &str| line[..line.find(pat).unwrap()].chars().count();
        let iface_title_col = char_col(&rows[panel_row_idx], "Interfaces");
        let routes_title_col = char_col(&rows[panel_row_idx], "Routes");
        assert!(buf.content[panel_row_idx * 120 + iface_title_col]
            .modifier
            .contains(Modifier::BOLD));
        assert!(!buf.content[panel_row_idx * 120 + routes_title_col]
            .modifier
            .contains(Modifier::BOLD));

        // End / Home respect active panel
        view.handle_key(press(KeyCode::End));
        assert_eq!(view.iface_scroll, 6);
        view.handle_key(press(KeyCode::Home));
        assert_eq!(view.iface_scroll, 0);

        // Switch to Routes and scroll past initial rows, including < 80 stacked layout
        view.handle_key(press(KeyCode::Char('s')));
        assert_eq!(view.network_panel, NetworkPanel::Routes);
        view.handle_key(press(KeyCode::Down));
        view.handle_key(press(KeyCode::Down));
        assert_eq!(view.route_scroll, 2);
        let routes_wide = render(120, 20, &mut view);
        assert!(routes_wide.contains("Focus[s]: Routes"));
        assert!(routes_wide.contains("Routes 3..5 of 5 *"));
        assert!(routes_wide.contains("10.0.2.0/24"));
        assert!(routes_wide.contains("10.0.4.0/24"));
        assert!(!routes_wide.contains("10.0.0.0/24"));

        let routes_stacked = render(76, 22, &mut view);
        assert!(routes_stacked.contains("Routes 3..3 of 5 *"));
        assert!(routes_stacked.contains("10.0.2.0/24"));

        // Filtering clamps active Route scroll cleanly ("eth3" matches 1 route)
        view.filter = "eth3".to_string();
        view.route_scroll = 10;
        view.scroll_by(-1);
        assert_eq!(view.route_scroll, 0);
        let filtered_routes = render(120, 20, &mut view);
        assert!(filtered_routes.contains("Routes (1) [Filter: \"eth3\" (1/5 matched)] *"));
        assert!(filtered_routes.contains("10.0.3.0/24"));

        // In Tab::Network detail modal, `n`/`p` steps the active Network panel (`route_scroll` when Routes is focused)
        view.filter.clear();
        view.route_scroll = 2;
        view.scroll = 0;
        view.detail = true;
        view.handle_key(press(KeyCode::Char('n')));
        assert_eq!(view.route_scroll, 3);
        assert_eq!(view.scroll, 0);
        view.handle_key(press(KeyCode::Char('p')));
        assert_eq!(view.route_scroll, 2);
        assert_eq!(view.scroll, 0);
        view.detail = false;

        // Switching tabs resets all table scroll positions cleanly
        view.handle_key(press(KeyCode::Tab));
        assert_eq!(view.tab, Tab::Ebpf);
        assert_eq!(view.iface_scroll, 0);
        assert_eq!(view.route_scroll, 0);
        assert_eq!(view.scroll, 0);
    }

    #[test]
    fn network_panel_title_handles_window_focus_and_narrow_fallbacks() {
        let win = CollectionWindow {
            start: 2,
            end: 5,
            matched: 8,
            total: 10,
        };
        let wide = network_panel_title(NetworkPanel::Interfaces, 80, win, Some("eth"), true);
        assert_eq!(
            wide,
            " Interfaces 3..5 of 8 [Filter: \"eth\" (8/10 matched)] * "
        );

        let tight = network_panel_title(NetworkPanel::Routes, 18, win, Some("eth"), true);
        assert_eq!(tight, " Routes (8/10) ");

        let unfiltered_tight = network_panel_title(
            NetworkPanel::Interfaces,
            20,
            CollectionWindow {
                start: 2,
                end: 6,
                matched: 7,
                total: 7,
            },
            None,
            true,
        );
        assert_eq!(unfiltered_tight, " Interfaces (4/7) ");

        let empty_tight = network_panel_title(
            NetworkPanel::Interfaces,
            22,
            CollectionWindow {
                start: 0,
                end: 0,
                matched: 0,
                total: 2,
            },
            Some("eth"),
            true,
        );
        assert_eq!(empty_tight, " Interfaces (0/2) * ");
    }

    #[test]
    fn network_detail_modal_tracks_active_panel_and_steps_items() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkNamespace, NetworkReport, RouteRecord,
            SocketProtocol, SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv4Addr};

        let mut net_report = NetworkReport::new(100, 20, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report.set_namespace(Some(
            NetworkNamespace::new("prod-ns", Some(4026539999)).unwrap(),
        ));

        net_report
            .push_interface(
                InterfaceRecord::new("eth0", InterfaceOperState::Up)
                    .unwrap()
                    .with_mtu(1500)
                    .with_speed_mbps(1000),
            )
            .unwrap();
        net_report
            .push_interface(
                InterfaceRecord::new("wg0", InterfaceOperState::Unknown)
                    .unwrap()
                    .with_mtu(1420)
                    .with_speed_mbps(10_000)
                    .with_flags(vec!["POINTOPOINT".into(), "NOARP".into()])
                    .unwrap(),
            )
            .unwrap();

        net_report
            .push_route(
                RouteRecord::new(IpAddr::V4(Ipv4Addr::new(10, 8, 0, 0)), 24, "wg0")
                    .unwrap()
                    .with_source_prefix(IpAddr::V4(Ipv4Addr::new(10, 8, 0, 2)), 32)
                    .unwrap()
                    .with_metric(50),
            )
            .unwrap();
        net_report
            .push_route(
                RouteRecord::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0, "eth0")
                    .unwrap()
                    .with_gateway(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)))
                    .unwrap()
                    .with_metric(100),
            )
            .unwrap();

        net_report
            .push_socket(
                SocketRecord::new(
                    SocketProtocol::Udp,
                    IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                    51820,
                    SocketState::Closed,
                )
                .with_inode(7001),
            )
            .unwrap();

        let mut snapshot = Snapshot::new(0, 10, SnapshotMode::Fixture);
        snapshot
            .push(
                MetricObservation::new(
                    "network.wg0.rx.errors",
                    "proc.net.dev",
                    Unit::Count,
                    0,
                    MetricState::Available(MetricValue::Integer(2)),
                )
                .unwrap(),
            )
            .unwrap();

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: Some(net_report),
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::Network,
            network_panel: NetworkPanel::Interfaces,
            detail: true,
            fixture: true,
            ..View::default()
        };

        let press = |code| event::KeyEvent::from(code);

        // Interface detail selects scrolled interface and steps with n/p
        view.handle_key(press(KeyCode::Char('n')));
        assert_eq!(view.iface_scroll, 1);
        let iface_modal = render(100, 30, &mut view);
        assert!(iface_modal.contains("Interface detail | Enter returns"));
        assert!(iface_modal.contains("--- Selected Interface [2/2] ---"));
        assert!(iface_modal.contains("Interface: wg0: state unknown"));
        assert!(iface_modal.contains("Speed: 10000 Mbps"));
        assert!(iface_modal.contains("err: 2"));
        assert!(iface_modal.contains("prod-ns (inode: 4026539999)"));

        view.handle_key(press(KeyCode::Char('p')));
        assert_eq!(view.iface_scroll, 0);
        let iface_first = render(100, 30, &mut view);
        assert!(iface_first.contains("--- Selected Interface [1/2] ---"));
        assert!(iface_first.contains("Interface: eth0: state up"));

        // Switching to Routes detail surfaces selected route + source prefix and steps via n/p
        view.network_panel = NetworkPanel::Routes;
        let route_modal = render(100, 30, &mut view);
        assert!(route_modal.contains("Route detail | Enter returns"));
        assert!(route_modal.contains("--- Selected Route [1/2] ---"));
        assert!(route_modal.contains("Destination: 10.8.0.0/24"));
        assert!(route_modal.contains("Gateway: direct / on-link"));
        assert!(route_modal.contains("Source Prefix: 10.8.0.2/32"));

        view.handle_key(press(KeyCode::Char('n')));
        assert_eq!(view.route_scroll, 1);
        let route_second = render(100, 30, &mut view);
        assert!(route_second.contains("--- Selected Route [2/2] ---"));
        assert!(route_second.contains("Destination: 0.0.0.0/0"));
        assert!(route_second.contains("Gateway: 192.168.1.1"));
        assert!(route_second.contains("Source Prefix: -"));

        // Filtered Route / Interface zero-match and Socket detail fallback remain explicit
        view.filter = "10.8".to_string();
        let route_filtered = render(100, 30, &mut view);
        assert!(route_filtered.contains("Route detail [Filter: \"10.8\"] | Enter returns"));
        assert!(route_filtered.contains("--- Selected Route [1/1] [Filter: \"10.8\"] ---"));

        view.filter = "no-match".to_string();
        let route_nomatch = render(100, 30, &mut view);
        assert!(route_nomatch.contains("No routes match filter \"no-match\" (2 total routes)"));

        view.network_panel = NetworkPanel::Interfaces;
        let iface_nomatch = render(100, 30, &mut view);
        assert!(iface_nomatch
            .contains("No network interfaces match filter \"no-match\" (2 total interfaces)"));

        view.network_panel = NetworkPanel::Sockets;
        view.filter.clear();
        let sock_modal = render(100, 30, &mut view);
        assert!(sock_modal.contains("Socket detail | Enter returns"));
        assert!(sock_modal.contains("--- Selected Socket [1/1] ---"));
        assert!(sock_modal.contains("51820"));
    }

    #[test]
    fn history_replay_quick_jump_cursor_pin_and_delta_behave_cleanly() {
        let mut view = View {
            fixture: true,
            ..View::default()
        };
        let press = |code| event::KeyEvent::from(code);

        // Empty history: jump/step keybindings are safe no-ops and do not set paused
        assert!(!view.handle_key(press(KeyCode::Char('{'))));
        assert!(!view.handle_key(press(KeyCode::Char('}'))));
        assert!(!view.paused);
        assert_eq!(view.history_cursor, None);
        assert_eq!(history_replay_delta(&view), None);

        // Push 10 samples at 1-second monotonic spacing (0s..9s)
        for i in 0u64..10 {
            view.push_update(Update {
                snapshot: Snapshot::new(i * 1_000_000_000, 5, SnapshotMode::Fixture),
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            });
        }
        assert_eq!(view.history.len(), 10);

        // `{` jumps directly to oldest retained sample (index 0, -9.0s from latest)
        view.handle_key(press(KeyCode::Char('{')));
        assert!(view.paused);
        assert_eq!(view.history_cursor, Some(9));
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 0);
        assert_eq!(history_replay_delta(&view).as_deref(), Some("-9.0s"));

        let oldest_out = render(140, 30, &mut view);
        assert!(oldest_out.contains("PAUSED [-9/10]"));
        assert!(oldest_out.contains("dt -9.0s"));

        // Paused push_update shifts cursor along so viewed sample remains accurate
        view.push_update(Update {
            snapshot: Snapshot::new(10_000_000_000, 5, SnapshotMode::Fixture),
            network: None,
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });
        assert_eq!(view.history_cursor, Some(10));
        assert_eq!(view.update.as_ref().unwrap().snapshot.monotonic_ns(), 0);
        assert_eq!(history_replay_delta(&view).as_deref(), Some("-10.0s"));

        // `}` jumps to newest retained sample while keeping replay paused (no dt suffix at offset 0)
        view.handle_key(press(KeyCode::Char('}')));
        assert!(view.paused);
        assert_eq!(view.history_cursor, Some(0));
        assert_eq!(
            view.update.as_ref().unwrap().snapshot.monotonic_ns(),
            10_000_000_000
        );
        assert_eq!(history_replay_delta(&view), None);
        let newest_paused_out = render(140, 30, &mut view);
        assert!(newest_paused_out.contains("PAUSED [-0/11]"));
        assert!(!newest_paused_out.contains("dt -"));

        // `Space` resumes live mode and clears history_cursor
        view.handle_key(press(KeyCode::Char(' ')));
        assert!(!view.paused);
        assert_eq!(view.history_cursor, None);

        // Non-monotonic snapshot regression returns None from history_replay_delta instead of underflow
        view.paused = true;
        view.history_cursor = Some(1);
        view.update = Some(Update {
            snapshot: Snapshot::new(99_000_000_000, 5, SnapshotMode::Fixture),
            network: None,
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });
        assert_eq!(history_replay_delta(&view), None);

        // Single-sample history (`len == 1`) clamps `{`, `}`, `[`, `]` safely at offset 0
        let mut single = View {
            fixture: true,
            ..View::default()
        };
        single.push_update(Update {
            snapshot: Snapshot::new(1_000_000_000, 5, SnapshotMode::Fixture),
            network: None,
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });
        single.handle_key(press(KeyCode::Char('{')));
        assert_eq!(single.history_cursor, Some(0));
        single.handle_key(press(KeyCode::Char('[')));
        assert_eq!(single.history_cursor, Some(0));
        single.handle_key(press(KeyCode::Char(']')));
        assert_eq!(single.history_cursor, Some(0));
        single.handle_key(press(KeyCode::Char('}')));
        assert_eq!(single.history_cursor, Some(0));

        // Space pause (`history_cursor == None`) pins to offset 1 if push_update arrives while paused
        single.handle_key(press(KeyCode::Char(' '))); // resume live
        single.handle_key(press(KeyCode::Char(' '))); // pause at 1s sample with cursor = None
        assert!(single.paused);
        assert_eq!(single.history_cursor, None);
        single.push_update(Update {
            snapshot: Snapshot::new(2_000_000_000, 5, SnapshotMode::Fixture),
            network: None,
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });
        assert_eq!(single.history_cursor, Some(1));
        assert_eq!(
            single.update.as_ref().unwrap().snapshot.monotonic_ns(),
            1_000_000_000
        );
        single.handle_key(press(KeyCode::Char(']')));
        assert_eq!(single.history_cursor, Some(0));
        assert_eq!(
            single.update.as_ref().unwrap().snapshot.monotonic_ns(),
            2_000_000_000
        );

        // Paused before the first sample: that sample is pinned and shown,
        // and history keeps growing during the pause without moving the view.
        let mut early = View {
            fixture: true,
            paused: true,
            ..View::default()
        };
        for ns in [1_000_000_000u64, 2_000_000_000, 3_000_000_000] {
            early.push_update(Update {
                snapshot: Snapshot::new(ns, 5, SnapshotMode::Fixture),
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            });
        }
        assert_eq!(early.history.len(), 3);
        assert_eq!(
            early.update.as_ref().unwrap().snapshot.monotonic_ns(),
            1_000_000_000
        );
        early.handle_key(press(KeyCode::Char('}')));
        assert_eq!(
            early.update.as_ref().unwrap().snapshot.monotonic_ns(),
            3_000_000_000
        );

        // Ring eviction at MAX_VIEW_HISTORY keeps oldest paused view synchronized with history.front()
        let mut ring = View {
            fixture: true,
            ..View::default()
        };
        for i in 0u64..(MAX_VIEW_HISTORY as u64) {
            ring.push_update(Update {
                snapshot: Snapshot::new(i * 1_000_000_000, 5, SnapshotMode::Fixture),
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            });
        }
        ring.handle_key(press(KeyCode::Char('{')));
        assert_eq!(ring.history_cursor, Some(MAX_VIEW_HISTORY - 1));
        assert_eq!(ring.update.as_ref().unwrap().snapshot.monotonic_ns(), 0);
        ring.push_update(Update {
            snapshot: Snapshot::new(
                (MAX_VIEW_HISTORY as u64) * 1_000_000_000,
                5,
                SnapshotMode::Fixture,
            ),
            network: None,
            ebpf: None,
            collected_at: Instant::now(),
            skipped_updates: 0,
        });
        assert_eq!(ring.history_cursor, Some(MAX_VIEW_HISTORY - 1));
        assert_eq!(
            ring.update.as_ref().unwrap().snapshot.monotonic_ns(),
            1_000_000_000
        );
        assert_eq!(
            ring.history.front().unwrap().snapshot.monotonic_ns(),
            1_000_000_000
        );
    }

    #[test]
    fn ebpf_tab_renders_ipv6_endpoints_and_responsive_layouts() {
        use lidb_core::ebpf::{EbpfEventType, EbpfLifecycleEvent};
        use lidb_core::network::SocketState;
        use std::net::{IpAddr, Ipv6Addr};

        let mut report = EbpfReport::new(SnapshotMode::Fixture, 500);
        report.set_status(SourceAvailability::Available);

        let remote_v6: IpAddr = "2001:db8::1".parse().unwrap();
        let event = EbpfLifecycleEvent::new(
            EbpfEventType::TcpConnect,
            123_456_789,
            9001,
            "nginx",
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            51234,
            remote_v6,
            443,
        )
        .unwrap()
        .with_states(Some(SocketState::SynSent), Some(SocketState::Established))
        .with_round_trip_us(Some(12400));
        report.push_event(event);

        let mut view = fixture();
        view.tab = Tab::Ebpf;
        view.update.as_mut().unwrap().ebpf = Some(report);

        // Wide layout (>= 110): shows Family and separate bracketed IPv6 Source / Destination columns
        let wide = render(120, 30, &mut view);
        assert!(wide.contains("Family"));
        assert!(wide.contains("[::1]:51234"));
        assert!(wide.contains("[2001:db8::1]:443"));
        assert!(wide.contains("syn_sent -> established"));
        assert!(wide.contains("12.4ms"));

        // Medium layout (78..110): drops Family to keep transition + RTT + source IPv6 legible
        let medium = render(85, 30, &mut view);
        assert!(!medium.contains("Family"));
        assert!(medium.contains("nginx [9001]"));
        assert!(medium.contains("[::1]:51234"));
        assert!(medium.contains("syn_sent -> established"));
        assert!(medium.contains("12.4ms"));
        assert!(medium.contains("Events 1..1 of 1"));

        // Narrow layout (< 78): combines Source -> Destination into Endpoints column
        let narrow = render(76, 30, &mut view);
        assert!(narrow.contains("Endpoints"));
        assert!(narrow.contains("[::1]:51234 -> [2001:db8::1]:443"));

        // Minimum supported 35-col table keeps endpoint preview visible and height<=10 overview clean
        let min_table = render(35, 15, &mut view);
        assert!(min_table.contains("[::1]"));
        assert!(min_table.contains("12.4ms"));
        assert!(render(40, 15, &mut view).contains("Endpoints"));
        let min_overview = render(35, 10, &mut view);
        assert!(min_overview.contains("eBPF Lifecycle Overview"));

        // Narrow filtered panel falls back cleanly to compact Events (1/1) title
        view.filter = "[2001:db8::1]:443".to_string();
        let compact = render(36, 30, &mut view);
        assert!(compact.contains("Events (1/1)"));
        view.filter.clear();

        // Detail modal uses bracketed IPv6 endpoints and shared transition formatter
        view.detail = true;
        let detail = render(90, 30, &mut view);
        assert!(detail.contains("eBPF Event detail | Enter returns"));
        assert!(detail.contains("Source Endpoint: [::1]:51234"));
        assert!(detail.contains("Destination Endpoint: [2001:db8::1]:443"));
        assert!(detail.contains("State Transition: syn_sent -> established"));
        assert!(detail.contains("12.4ms"));
    }

    #[test]
    fn header_tabs_and_metrics_titles_adapt_to_narrow_widths() {
        let mut view = fixture();

        // Wide layout (>= 80 / inner 78) shows full tab bar, read-only banner, and history shortcut hint
        let wide = render(80, 30, &mut view);
        assert!(wide.contains("1: Metrics"));
        assert!(!wide.contains("[1/4 Metrics]"));
        assert!(wide.contains("read-only host metrics"));
        assert!(wide.contains("[ ] { } history"));

        // Narrow/medium header (< 78 inner width) retains active tab badge across boundaries
        view.tab = Tab::Network;
        let medium = render(79, 30, &mut view);
        assert!(medium.contains("[3/4 Network]"));
        assert!(!medium.contains("1: Metrics"));
        assert!(render(96, 30, &mut view).contains("[ ] { } history"));

        view.tab = Tab::CpuMemory;
        let split_boundary = render(54, 30, &mut view);
        assert!(split_boundary.contains("[2/4 CPU/Mem]"));

        let inline_boundary = render(53, 30, &mut view);
        assert!(inline_boundary.contains("[2/4 CPU/Mem]"));

        view.tab = Tab::Ebpf;
        let narrow = render(42, 30, &mut view);
        assert!(narrow.contains("[4/4 eBPF]"));
        assert!(narrow.contains("fixture"));

        // Long active filter query falls back cleanly in header title without border overflow
        view.tab = Tab::Metrics;
        view.filter = "memory.available_very_long_filter_query".to_string();
        let filtered_narrow = render(36, 30, &mut view);
        assert!(filtered_narrow.contains("[1/4 Metrics]"));
        assert!(filtered_narrow.contains("LiDB fixture [filter]"));
        assert!(!filtered_narrow.contains("read-only host metrics"));
        view.filter.clear();

        // Unfiltered Metrics title drops long monotonic timestamp at 35 cols instead of clipping
        let long_mono_snap = Snapshot::new(10_000_000_000_000_000_000, 100, SnapshotMode::Fixture);
        view.update.as_mut().unwrap().snapshot = long_mono_snap;
        let min_metrics = render(35, 30, &mut view);
        assert!(min_metrics.contains("LiDB fixture"));
        assert!(!min_metrics.contains("read-only host metrics"));
        assert!(min_metrics.contains("Metrics (0)"));
        assert!(!min_metrics.contains("10000000000000000000ns"));
    }

    #[test]
    fn cpu_mem_and_network_panels_adapt_titles_gauges_and_summary_cleanly() {
        use lidb_core::network::{NetworkNamespace, NetworkReport, SourceAvailability};

        const GIB: u64 = 1_073_741_824;
        let mut snapshot = Snapshot::new(0, 100, SnapshotMode::Fixture);
        for (name, val) in [
            ("memory.total.bytes", 16 * GIB),
            ("memory.used.bytes", 4 * GIB),
            ("memory.available.bytes", 10 * GIB),
            ("swap.total.bytes", 8 * GIB),
            ("swap.used.bytes", 2 * GIB),
        ] {
            snapshot
                .push(
                    MetricObservation::new(
                        name,
                        "procfs/meminfo",
                        Unit::Bytes,
                        0,
                        MetricState::Available(MetricValue::Integer(val)),
                    )
                    .unwrap(),
                )
                .unwrap();
        }

        let mut net_report = NetworkReport::new(0, 10, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::PermissionDenied("restricted".into()));
        net_report.set_sockets_status(SourceAvailability::Unsupported("no proc".into()));
        net_report.set_namespace(Some(
            NetworkNamespace::new("current", Some(4_026_531_992)).unwrap(),
        ));

        // Verify all SourceAvailability short tags
        assert_eq!(availability_short_tag(&SourceAvailability::Available), "ok");
        assert_eq!(
            availability_short_tag(&SourceAvailability::Unsupported("x".into())),
            "unsupp"
        );
        assert_eq!(
            availability_short_tag(&SourceAvailability::Disabled("x".into())),
            "off"
        );
        assert_eq!(
            availability_short_tag(&SourceAvailability::PermissionDenied("x".into())),
            "denied"
        );
        assert_eq!(
            availability_short_tag(&SourceAvailability::TemporarilyUnavailable("x".into())),
            "temp"
        );
        assert_eq!(
            availability_short_tag(&SourceAvailability::Error("x".into())),
            "err"
        );

        let mut view = View {
            update: Some(Update {
                snapshot,
                network: None,
                ebpf: None,
                collected_at: Instant::now(),
                skipped_updates: 0,
            }),
            tab: Tab::CpuMemory,
            ..View::default()
        };

        // At 100x30 (50/50 -> 48 inner cols), full 2-decimal GiB + avail renders cleanly
        let wide_cpu = render(100, 30, &mut view);
        assert!(wide_cpu.contains("4.00 GiB / 16.00 GiB (25%, 10.00 GiB avail)"));

        // At 70x30 (RAM & Swap split 35/35 -> 33 inner cols), fit-checked GiB labels keep availability and %
        let split_cpu = render(70, 30, &mut view);
        assert!(split_cpu.contains("4.0/16.0G (25%, 10.0G avail)"));
        assert!(split_cpu.contains("2.00 GiB / 8.00 GiB (25%)"));

        // At 35x30, long CPU & PSI/Load panel titles fall back without overflowing borders
        let narrow_cpu = render(35, 30, &mut view);
        assert!(!narrow_cpu.contains("Overall CPU Utilization"));
        assert!(narrow_cpu.contains("CPU Utilization"));
        assert!(!narrow_cpu.contains("/proc/pressure"));
        assert!(narrow_cpu.contains("PSI & Load"));

        // Tab::Network with network == None wraps loading guidance cleanly at 35 cols
        view.tab = Tab::Network;
        let net_loading = render(35, 24, &mut view);
        assert!(net_loading.contains("awaiting next"));
        assert!(net_loading.contains("sample."));

        // Populated Network summary adapts cleanly via fit-checking across 180, 150, 80, 60, and 35 cols
        view.update.as_mut().unwrap().network = Some(net_report);
        view.network_panel = NetworkPanel::Interfaces;
        let net_180 = render(180, 24, &mut view);
        assert!(net_180.contains("Namespace: current (inode: 4026531992)"));
        assert!(net_180.contains("Sockets: unsupported (dropped: 0)"));

        let net_150 = render(150, 24, &mut view);
        assert!(net_150.contains("ns:current (4026531992)"));
        assert!(net_150.contains("I:ok(0) R:denied(0) S:unsupp(0)"));

        let net_82 = render(82, 24, &mut view);
        assert!(net_82.contains("ns:current (4026531992)"));
        assert!(net_82.contains("I:ok(0) R:denied(0) S:unsupp(0)"));

        let net_80 = render(80, 24, &mut view);
        assert!(net_80.contains("ns:current (4026531992)"));
        assert!(net_80.contains("Focus[s]: Interfaces"));
        assert!(net_80.contains("I:ok R:denied S:unsupp"));

        let net_60 = render(60, 24, &mut view);
        assert!(net_60.contains("ns:current (4026531992)"));
        assert!(net_60.contains("Focus[s]: Interfaces"));

        let net_35 = render(35, 24, &mut view);
        assert!(net_35.contains("ns:current"));
        assert!(net_35.contains("Focus[s]: Interfaces"));
    }

    #[test]
    fn network_routes_and_sockets_adapt_columns_responsively() {
        use lidb_core::network::{
            InterfaceOperState, InterfaceRecord, NetworkReport, RouteRecord, SocketProtocol,
            SocketRecord, SocketState, SourceAvailability,
        };
        use std::net::{IpAddr, Ipv6Addr};

        let mut net_report = NetworkReport::new(100, 10, SnapshotMode::Fixture);
        net_report.set_interfaces_status(SourceAvailability::Available);
        net_report.set_routes_status(SourceAvailability::Available);
        net_report.set_sockets_status(SourceAvailability::Available);
        net_report
            .push_interface(InterfaceRecord::new("wlp0s20f3", InterfaceOperState::Up).unwrap())
            .unwrap();

        let route = RouteRecord::new("2001:db8::".parse().unwrap(), 48, "wlp0s20f3")
            .unwrap()
            .with_gateway("fe80::1".parse().unwrap())
            .unwrap()
            .with_metric(777);
        net_report.push_route(route).unwrap();

        let sock = SocketRecord::new(
            SocketProtocol::Tcp,
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            51234,
            SocketState::Established,
        )
        .with_remote("2001:db8::1".parse().unwrap(), 443)
        .unwrap()
        .with_inode(987_654_321);
        net_report.push_socket(sock).unwrap();

        let mut view = fixture();
        view.tab = Tab::Network;
        view.update.as_mut().unwrap().network = Some(net_report);

        let render_rows = |width: u16, height: u16, v: &mut View| -> Vec<String> {
            render(width, height, v)
                .chars()
                .collect::<Vec<_>>()
                .chunks(width as usize)
                .map(|c| c.iter().collect())
                .collect()
        };

        // Wide (120 cols): Routes shows Metric/777/wlp0s20f3 and Sockets shows separate Local/Remote + Inode
        let wide_rows = render_rows(120, 30, &mut view);
        let wide = wide_rows.join("\n");
        let wide_route_hdr = wide_rows
            .iter()
            .find(|r| r.contains("Destination"))
            .unwrap();
        assert!(wide_route_hdr.contains("Metric"));
        assert!(wide.contains("777"));
        assert!(wide.contains("wlp0s20f3"));
        assert!(wide.contains("[::1]:51234"));
        assert!(wide.contains("[2001:db8::1]:443"));
        assert!(wide.contains("987654321"));

        // Standard (80 cols -> route_area=40): Routes omits Metric to preserve IPv6 prefix/gw; Sockets keeps separate cols + Inode
        let std_rows = render_rows(80, 30, &mut view);
        let standard = std_rows.join("\n");
        let std_route_hdr = std_rows.iter().find(|r| r.contains("Destination")).unwrap();
        assert!(!std_route_hdr.contains("Metric"));
        assert!(!standard.contains("777"));
        assert!(standard.contains("2001:db8::/48"));
        assert!(standard.contains("fe80::1"));
        let std_sock_hdr = std_rows.iter().find(|r| r.contains("Proto")).unwrap();
        assert!(std_sock_hdr.contains("Local") && std_sock_hdr.contains("Remote"));
        assert!(standard.contains("[::1]:51234"));
        assert!(standard.contains("[2001:db8::1]:443"));
        assert!(standard.contains("987654321"));

        // Medium (64 cols -> stacked routes=64 >= 52; sockets=64 in 50..76): Sockets combines Endpoints while keeping Inode
        let med_rows = render_rows(64, 30, &mut view);
        let medium = med_rows.join("\n");
        let med_route_hdr = med_rows.iter().find(|r| r.contains("Destination")).unwrap();
        assert!(med_route_hdr.contains("Metric"));
        assert!(medium.contains("777"));
        let med_sock_hdr = med_rows.iter().find(|r| r.contains("Proto")).unwrap();
        assert!(med_sock_hdr.contains("Endpoints") && med_sock_hdr.contains("Inode"));
        assert!(medium.contains("[::1]:51234 -> [2001:db8::1]:443"));
        assert!(medium.contains("987654321"));

        // Exact Sockets/Routes tier boundaries (76 vs 75, 52 vs 51, 50 vs 49)
        let s76_rows = render_rows(76, 30, &mut view);
        let s76_sock_hdr = s76_rows.iter().find(|r| r.contains("Proto")).unwrap();
        assert!(s76_sock_hdr.contains("Local") && s76_sock_hdr.contains("Remote"));

        let s75_rows = render_rows(75, 30, &mut view);
        let s75_sock_hdr = s75_rows.iter().find(|r| r.contains("Proto")).unwrap();
        assert!(s75_sock_hdr.contains("Endpoints") && s75_sock_hdr.contains("Inode"));

        let s52_rows = render_rows(52, 30, &mut view);
        assert!(s52_rows
            .iter()
            .find(|r| r.contains("Destination"))
            .unwrap()
            .contains("Metric"));

        let s51_rows = render_rows(51, 30, &mut view);
        assert!(!s51_rows
            .iter()
            .find(|r| r.contains("Destination"))
            .unwrap()
            .contains("Metric"));

        let s50_rows = render_rows(50, 30, &mut view);
        assert!(s50_rows
            .iter()
            .find(|r| r.contains("Proto"))
            .unwrap()
            .contains("Inode"));

        let s49_rows = render_rows(49, 30, &mut view);
        assert!(!s49_rows
            .iter()
            .find(|r| r.contains("Proto"))
            .unwrap()
            .contains("Inode"));
        assert!(s49_rows.join("\n").contains("established"));

        // Narrow & minimum (35 cols): Routes omits Metric; Sockets drops Inode while keeping established + [::1]:51234
        let nar_rows = render_rows(35, 30, &mut view);
        let narrow = nar_rows.join("\n");
        let nar_route_hdr = nar_rows.iter().find(|r| r.contains("Destination")).unwrap();
        assert!(!nar_route_hdr.contains("Metric"));
        assert!(!narrow.contains("777"));
        let nar_sock_hdr = nar_rows.iter().find(|r| r.contains("Proto")).unwrap();
        assert!(nar_sock_hdr.contains("Endpoints") && !nar_sock_hdr.contains("Inode"));
        assert!(narrow.contains("established"));
        assert!(narrow.contains("[::1]:51234"));
    }
}
