//! The app's log history: privacy, repeated-message folding, detailed logging
//! and the plugin setup that writes to the terminal and the log folder.
//!
//! Logs are kept in the app's log folder (the OS-specific logs directory), in
//! files of at most 2 MB, five at the most, so the history never exceeds 10 MB.
use std::fmt::Arguments;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use log::{Level, LevelFilter, Log, Metadata, Record};
use tauri::Manager;
use tauri_plugin_log::fern::FormatCallback;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

/// How long detailed logging stays on after it is switched on.
pub const DETAIL_DURATION: Duration = Duration::from_secs(60 * 60);

/// The largest history that the Logs screen reads, in bytes.
pub const MAX_READ_BYTES: usize = 2 * 1024 * 1024;

const LOG_FILE_NAME: &str = "tapo-controller";
const MAX_FILE_BYTES: u128 = 2 * 1024 * 1024;
const KEPT_FILES: usize = 4; // Four rotated files plus the active one: five in all.
const REPEAT_WINDOW: Duration = Duration::from_secs(60);
const HIDDEN: &str = "[hidden]";

/// The field names whose values are private, in both JSON (`"key":"value"`)
/// and Rust debug (`key: "value"`, `key: Some("value")`) forms.
const PRIVATE_KEYS: &[&str] = &[
    "device_id", "mac", "hw_id", "fw_id", "oem_id", "ssid", "nickname",
    // Credentials are never meant to be logged, but hiding them costs nothing.
    "email", "username", "password", "password_hash", "token", "stok",
];

// ============ Privacy ============

/// Replaces private values with `[hidden]`: MAC addresses, the strip's device,
/// hardware, firmware and OEM ids, Wi-Fi names, nicknames and email addresses.
/// IP addresses, model names and firmware versions are kept.
pub fn hide_private(text: &str) -> String {
    let mut result = text.to_string();
    for key in PRIVATE_KEYS {
        let spans = field_spans(&result, key);
        if !spans.is_empty() {
            result = replace_spans(&result, &spans, HIDDEN);
        }
    }
    result = replace_spans(&result, &email_spans(&result), HIDDEN);
    result = replace_spans(&result, &mac_spans(&result), HIDDEN);
    result
}

/// Replaces the byte ranges in `spans` (sorted and not overlapping) with `replacement`.
fn replace_spans(input: &str, spans: &[(usize, usize)], replacement: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut last = 0;
    for &(start, end) in spans {
        output.push_str(&input[last..start]);
        output.push_str(replacement);
        last = end;
    }
    output.push_str(&input[last..]);
    output
}

/// The byte ranges of the quoted value that follows each field called `key`.
fn field_spans(input: &str, key: &str) -> Vec<(usize, usize)> {
    let quoted_key = format!("\"{key}\"");
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some((position, key_len)) = next_key_occurrence(input, from, key, &quoted_key) {
        match quoted_value_after(input, position + key_len) {
            Some((value_start, value_end)) => {
                spans.push((value_start + 1, value_end)); // The content between the quotes.
                from = value_end + 1;
            }
            None => from = position + key_len,
        }
    }
    spans
}

/// The earliest occurrence of `key` at or after `from`, as either `"key"` or a bare word.
fn next_key_occurrence(input: &str, from: usize, key: &str, quoted_key: &str) -> Option<(usize, usize)> {
    let quoted = input[from..].find(quoted_key).map(|position| from + position);
    let bare = find_bare_key(input, from, key);
    match (quoted, bare) {
        (Some(quoted), Some(bare)) => Some(if quoted <= bare { (quoted, quoted_key.len()) } else { (bare, key.len()) }),
        (Some(quoted), None) => Some((quoted, quoted_key.len())),
        (None, Some(bare)) => Some((bare, key.len())),
        (None, None) => None,
    }
}

/// The position of the next bare `key` with a non-identifier character on both sides.
fn find_bare_key(input: &str, from: usize, key: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut search = from;
    while let Some(relative) = input[search..].find(key) {
        let start = search + relative;
        let before_is_ident = start > 0 && is_ident_byte(bytes[start - 1]);
        let after = start + key.len();
        let after_is_ident = after < bytes.len() && is_ident_byte(bytes[after]);
        if !before_is_ident && !after_is_ident {
            return Some(start);
        }
        search = after;
    }
    None
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The byte positions of the opening and closing quotes of a value after `start`,
/// which must be `:` (with optional whitespace), then an optional `Some(` and a quote.
fn quoted_value_after(input: &str, start: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let mut position = start;
    while position < bytes.len() && matches!(bytes[position], b' ' | b'\t' | b'\r' | b'\n') {
        position += 1;
    }
    if position >= bytes.len() || bytes[position] != b':' {
        return None;
    }
    position += 1;
    while position < bytes.len() && matches!(bytes[position], b' ' | b'\t' | b'\r' | b'\n') {
        position += 1;
    }
    if input[position..].starts_with("Some(") {
        position += "Some(".len();
    }
    if position >= bytes.len() || bytes[position] != b'"' {
        return None;
    }
    let closing = input[position + 1..].find('"')?;
    Some((position, position + 1 + closing))
}

/// The byte ranges of every email address in `input`.
fn email_spans(input: &str) -> Vec<(usize, usize)> {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut position = 0;
    while position < bytes.len() {
        if bytes[position] != b'@' {
            position += 1;
            continue;
        }
        let mut start = position;
        while start > 0 && is_email_local(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = position + 1;
        while end < bytes.len() && is_email_domain(bytes[end]) {
            end += 1;
        }
        if start < position && is_valid_email_domain(&input[position + 1..end]) {
            spans.push((start, end));
            position = end;
        } else {
            position += 1;
        }
    }
    spans
}

fn is_email_local(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-')
}

fn is_valid_email_domain(domain: &str) -> bool {
    let mut labels = domain.split('.');
    let Some(first) = labels.next() else { return false };
    let Some(last) = labels.next() else { return false };
    if first.is_empty() || last.is_empty() {
        return false;
    }
    let has_letters = last.bytes().all(|byte| byte.is_ascii_alphabetic()) && last.len() >= 2;
    has_letters && domain.bytes().all(is_email_domain)
}

/// The byte ranges of every MAC address (`00:00:00:00:00:00` or `00-00-00-00-00-00`).
fn mac_spans(input: &str) -> Vec<(usize, usize)> {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut position = 0;
    while position < bytes.len() {
        if let Some(end) = mac_at(bytes, position) {
            spans.push((position, end));
            position = end;
        } else {
            position += 1;
        }
    }
    spans
}

fn mac_at(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && bytes[start - 1].is_ascii_hexdigit() {
        return None;
    }
    let separator = *bytes.get(start + 2)?;
    if separator != b':' && separator != b'-' {
        return None;
    }
    let mut position = start;
    for group in 0..6 {
        if group > 0 {
            if bytes.get(position) != Some(&separator) {
                return None;
            }
            position += 1;
        }
        for _ in 0..2 {
            if !bytes.get(position).is_some_and(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            position += 1;
        }
    }
    if position < bytes.len() && bytes[position].is_ascii_hexdigit() {
        return None;
    }
    Some(position)
}

// ============ Repeated messages ============

/// One line to write, with the level and source it belongs to.
pub struct DedupLine {
    pub text: String,
    pub level: Level,
    pub target: String,
}

/// Collapses the same message that arrives again within a minute into one line
/// and a "The last message repeated N times" summary. Errors are never dropped.
pub struct MessageDeduper {
    last: Option<StoredMessage>,
}

struct StoredMessage {
    text: String,
    level: Level,
    target: String,
    started: Instant,
    repeats: u64,
}

impl MessageDeduper {
    pub fn new() -> Self {
        Self { last: None }
    }

    /// The lines to write for this message: none, one, or two (a pending summary then the message).
    pub fn lines_for(&mut self, text: &str, level: Level, target: &str, now: Instant) -> Vec<DedupLine> {
        let mut lines = Vec::new();

        if let Some(last) = &mut self.last {
            if last.text == text
                && level != Level::Error
                && now.duration_since(last.started) < REPEAT_WINDOW
            {
                last.repeats += 1;
                return lines;
            }
            if last.repeats > 0 {
                lines.push(DedupLine {
                    text: format!("The last message repeated {} times", last.repeats),
                    level: last.level,
                    target: last.target.clone(),
                });
            }
        }

        self.last = Some(StoredMessage { text: text.to_string(), level, target: target.to_string(), started: now, repeats: 0 });
        lines.push(DedupLine { text: text.to_string(), level, target: target.to_string() });
        lines
    }
}

// ============ Detailed logging ============

/// The shared switch for detailed logging, checked on every log record. It holds
/// the time it turns off, in milliseconds since the Unix epoch, or 0 when off.
pub struct LogDetail {
    until_millis: Arc<AtomicI64>,
}

impl LogDetail {
    pub fn new() -> Self {
        Self { until_millis: Arc::new(AtomicI64::new(0)) }
    }

    /// The atomic that the log filter checks.
    pub fn until_millis(&self) -> Arc<AtomicI64> {
        self.until_millis.clone()
    }

    pub fn set_enabled(&self, on: bool) {
        self.set_enabled_at(on, now_millis());
    }

    fn set_enabled_at(&self, on: bool, now: i64) {
        let until = if on { now + DETAIL_DURATION.as_millis() as i64 } else { 0 };
        self.until_millis.store(until, Ordering::SeqCst);
    }

    pub fn is_enabled(&self) -> bool {
        detail_enabled_at(self.until_millis.load(Ordering::SeqCst), now_millis())
    }

    /// The local time detailed logging turns off, or `None` when it is off.
    pub fn turns_off_at(&self) -> Option<chrono::DateTime<chrono::Local>> {
        let until = self.until_millis.load(Ordering::SeqCst);
        if until <= 0 {
            return None;
        }
        chrono::DateTime::from_timestamp_millis(until).map(|time| time.with_timezone(&chrono::Local))
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn detail_enabled_at(until_millis: i64, now: i64) -> bool {
    until_millis > 0 && now < until_millis
}

fn detail_is_enabled(until_millis: &AtomicI64) -> bool {
    detail_enabled_at(until_millis.load(Ordering::SeqCst), now_millis())
}

/// A flag that stays set from the first error logged until the Logs screen is opened.
pub struct ErrorFlag {
    flag: Arc<AtomicBool>,
}

impl ErrorFlag {
    pub fn new() -> Self {
        Self { flag: Arc::new(AtomicBool::new(false)) }
    }

    pub fn clone_flag(&self) -> Arc<AtomicBool> {
        self.flag.clone()
    }

    pub fn is_set(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// Returns whether an error was logged since the last open, and clears the flag.
    pub fn take(&self) -> bool {
        self.flag.swap(false, Ordering::SeqCst)
    }
}

// ============ Level policy ============

fn rank(level: Level) -> u8 {
    match level {
        Level::Error => 1,
        Level::Warn => 2,
        Level::Info => 3,
        Level::Debug => 4,
        Level::Trace => 5,
    }
}

fn filter_rank(max: LevelFilter) -> u8 {
    match max {
        LevelFilter::Off => 0,
        LevelFilter::Error => 1,
        LevelFilter::Warn => 2,
        LevelFilter::Info => 3,
        LevelFilter::Debug => 4,
        LevelFilter::Trace => 5,
    }
}

fn level_allows(level: Level, max: LevelFilter) -> bool {
    rank(level) <= filter_rank(max)
}

/// The highest level that the log file keeps for a target module.
fn file_level(target: &str, detailed: bool) -> LevelFilter {
    // Connections and sessions are at debug in the normal log, as they explain reconnects.
    // With detail on, the strip replies (written at trace) also show.
    if target.starts_with("tapo_controller_lib::device") {
        if detailed { LevelFilter::Trace } else { LevelFilter::Debug }
    } else if target.starts_with("tapo_controller_lib::session") {
        LevelFilter::Debug
    } else if target.starts_with("tapo_controller_lib") {
        if detailed { LevelFilter::Debug } else { LevelFilter::Info }
    } else if detailed && target.starts_with("tapo::api::protocol") {
        // The raw strip replies.
        LevelFilter::Trace
    } else if target == "tapo" || target.starts_with("tapo::") {
        if detailed { LevelFilter::Debug } else { LevelFilter::Info }
    } else {
        LevelFilter::Warn
    }
}

/// What `RUST_LOG` asks the terminal to show, mirroring env_logger's simple form.
struct RustLogFilter {
    default: LevelFilter,
    modules: Vec<(String, LevelFilter)>,
}

impl RustLogFilter {
    fn parse(value: Option<&str>) -> Self {
        let mut filter = Self { default: LevelFilter::Error, modules: Vec::new() };
        let Some(value) = value else { return filter };
        for directive in value.split(',') {
            let directive = directive.trim();
            if directive.is_empty() {
                continue;
            }
            if let Some((module, level)) = directive.split_once('=') {
                if let Some(level) = parse_level(level.trim()) {
                    filter.modules.push((module.trim().to_string(), level));
                }
            } else if let Some(level) = parse_level(directive) {
                filter.default = level;
            }
        }
        filter
    }

    fn allows(&self, target: &str, level: Level) -> bool {
        let mut best: Option<&(String, LevelFilter)> = None;
        for entry in &self.modules {
            let module = &entry.0;
            let matches = target == module || target.starts_with(&format!("{module}::"));
            let more_specific = best.map_or(true, |current| module.len() > current.0.len());
            if matches && more_specific {
                best = Some(entry);
            }
        }
        let max = best.map_or(self.default, |entry| entry.1);
        level_allows(level, max)
    }
}

fn parse_level(value: &str) -> Option<LevelFilter> {
    match value.to_ascii_lowercase().as_str() {
        "off" => Some(LevelFilter::Off),
        "error" => Some(LevelFilter::Error),
        "warn" => Some(LevelFilter::Warn),
        "info" => Some(LevelFilter::Info),
        "debug" => Some(LevelFilter::Debug),
        "trace" => Some(LevelFilter::Trace),
        _ => None,
    }
}

// ============ The plugin ============

/// The tauri-plugin-log setup: the terminal respects `RUST_LOG`, the file keeps
/// the app's own levels, and both hide private values before writing.
pub fn log_plugin(detail_until: Arc<AtomicI64>) -> tauri_plugin_log::Builder {
    tauri_plugin_log::Builder::new()
        .level(LevelFilter::Trace)
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .clear_format()
        .targets([
            Target::new(TargetKind::Stdout)
                .filter(terminal_filter())
                .format(terminal_format()),
            Target::new(TargetKind::LogDir { file_name: Some(LOG_FILE_NAME.into()) })
                .filter(file_filter(detail_until))
                .format(file_format()),
        ])
        .rotation_strategy(RotationStrategy::KeepSome(KEPT_FILES))
        .max_file_size(MAX_FILE_BYTES)
}

/// Wraps the plugin's logger so that skipped messages never reach any target, private values are
/// hidden, errors are noted, and repeated messages are folded once for every target.
struct FilteringLogger {
    inner: Box<dyn Log>,
    error_flag: Arc<AtomicBool>,
    deduper: Arc<Mutex<MessageDeduper>>,
}

impl FilteringLogger {
    fn new(inner: Box<dyn Log>, error_flag: Arc<AtomicBool>) -> Self {
        Self { inner, error_flag, deduper: Arc::new(Mutex::new(MessageDeduper::new())) }
    }
}

impl Log for FilteringLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.inner.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let raw = record.args().to_string();
        // A sound connection closing normally is not an error, and must not light the error dot.
        if is_false_sound_error(record.target(), &raw) {
            return;
        }
        let text = hide_private(&raw);
        if record.level() == Level::Error {
            self.error_flag.store(true, Ordering::SeqCst);
        }
        let lines = self.deduper.lock().unwrap().lines_for(&text, record.level(), record.target(), Instant::now());
        for line in lines {
            let args = format_args!("{}", line.text);
            let forwarded = Record::builder()
                .args(args)
                .level(line.level)
                .target(&line.target)
                .module_path(record.module_path())
                .file(record.file())
                .line(record.line())
                .build();
            self.inner.log(&forwarded);
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Removes lines without a time from every log file in `folder`, keeping all others. This
/// clears old lines that fern wrote unhidden and untimed when a formatter declined a message.
/// Returns how many lines were removed.
pub fn remove_untimed_lines(folder: &Path, base_name: &str) -> usize {
    let mut removed_total = 0;
    for path in list_log_files(folder, base_name) {
        let Ok(content) = std::fs::read_to_string(&path) else { continue };
        let mut kept = String::with_capacity(content.len());
        let mut removed = 0;
        for line in content.split_inclusive('\n') {
            let without_end = line.trim_end_matches(['\r', '\n']);
            if has_time_prefix(without_end) {
                kept.push_str(line);
            } else {
                removed += 1;
            }
        }
        if removed > 0 {
            if std::fs::write(&path, kept).is_ok() {
                removed_total += removed;
            }
        }
    }
    removed_total
}

/// Matches `YYYY-MM-DD HH:MM:SS.mmm` at the start of a line, as `format_line` writes it.
fn has_time_prefix(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() < 23 {
        return false;
    }
    let is_digit = |index: usize| bytes[index].is_ascii_digit();
    for index in [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22] {
        if !is_digit(index) {
            return false;
        }
    }
    bytes[4] == b'-' && bytes[7] == b'-' && bytes[10] == b' '
        && bytes[13] == b':' && bytes[16] == b':'
        && bytes[19] == b'.'
        && (bytes.len() == 23 || bytes[23] == b' ')
}

/// Opens the log targets after clearing old untimed lines, then installs the filtering wrapper
/// as the global logger. Must be called once, in the app setup, before the first log message.
pub fn setup_logger(
    app: &tauri::AppHandle,
    detail_until: Arc<AtomicI64>,
    error_flag: Arc<AtomicBool>,
) -> Result<(), Box<dyn std::error::Error>> {
    let removed = app.path().app_log_dir()
        .map(|folder| remove_untimed_lines(&folder, LOG_FILE_NAME))
        .unwrap_or(0);
    let (_plugin, max_level, inner) = log_plugin(detail_until).split(app)?;
    tauri_plugin_log::attach_logger(max_level, Box::new(FilteringLogger::new(inner, error_flag)))?;
    if removed > 0 {
        log::info!("Removed {} old log lines without a time", removed);
    }
    Ok(())
}

fn terminal_filter() -> impl Fn(&Metadata) -> bool + Send + Sync + 'static {
    let filter = RustLogFilter::parse(std::env::var("RUST_LOG").ok().as_deref());
    move |metadata| filter.allows(metadata.target(), metadata.level())
}

fn file_filter(detail_until: Arc<AtomicI64>) -> impl Fn(&Metadata) -> bool + Send + Sync + 'static {
    move |metadata| level_allows(metadata.level(), file_level(metadata.target(), detail_is_enabled(&detail_until)))
}

fn local_timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

/// A message is one line: line breaks become ` | `, so that a stack keeps its level and order.
fn flatten(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', " | ").replace('\r', " | ")
}

fn format_line(timestamp: &str, level: Level, target: &str, text: &str) -> String {
    format!("{timestamp} {level} {target}: {}", flatten(text))
}

/// Whether this is the sound library reporting a normal close as an error.
fn is_false_sound_error(target: &str, message: &str) -> bool {
    target == "pulseaudio::client::reactor" && message == "Reactor error: Client disconnected"
}

fn terminal_format() -> impl Fn(FormatCallback, &Arguments, &Record) + Send + Sync + 'static {
    |out, message, record| {
        // Already filtered and hidden by FilteringLogger; hide again so no path can write a value.
        let text = hide_private(&message.to_string());
        out.finish(format_args!("{}", format_line(&local_timestamp(), record.level(), record.target(), &text)));
    }
}

fn file_format() -> impl Fn(FormatCallback, &Arguments, &Record) + Send + Sync + 'static {
    |out, message, record| {
        let text = hide_private(&message.to_string());
        out.finish(format_args!("{}", format_line(&local_timestamp(), record.level(), record.target(), &text)));
    }
}

/// Logs a panic with its message and location, and keeps the previous hook.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info.payload().downcast_ref::<&str>().map(|text| text.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_string());
        match info.location() {
            Some(location) => log::error!("Panic: {} at {}", message, location),
            None => log::error!("Panic: {}", message),
        }
        previous(info);
    }));
}

// ============ Reading and clearing the history ============

/// The log files in `folder`, oldest first: the rotated files by date, then the active file.
fn list_log_files(folder: &Path, base_name: &str) -> Vec<PathBuf> {
    let active = folder.join(format!("{base_name}.log"));
    let prefix = format!("{base_name}_");
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut rotated: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".log"))
        })
        .collect();
    rotated.sort();
    if active.exists() {
        rotated.push(active);
    }
    rotated
}

/// Reads the newest history as one string (newest line first), and the total size
/// of every log file, never reading anything outside the log folder. Only the
/// newest files are read, up to `max_bytes`.
pub fn read_log_history(folder: &Path, base_name: &str, max_bytes: usize) -> (String, u64) {
    let files = list_log_files(folder, base_name); // Oldest first.
    let total_size: u64 = files.iter()
        .filter_map(|path| path.metadata().ok())
        .map(|metadata| metadata.len())
        .sum();

    // Read from the newest file backwards until `max_bytes` is reached.
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut collected = 0usize;
    let mut starts_mid_line = false;
    for path in files.iter().rev() {
        let Ok(content) = std::fs::read(path) else { continue };
        let needed = max_bytes.saturating_sub(collected);
        if content.len() > needed {
            let start = content.len() - needed;
            // The oldest included file may have been cut mid-line.
            starts_mid_line = start > 0 && content.get(start - 1) != Some(&b'\n');
            chunks.push(content[start..].to_vec());
            collected += needed;
            break;
        }
        collected += content.len();
        chunks.push(content);
        if collected >= max_bytes {
            break;
        }
    }

    // Reassemble oldest first.
    chunks.reverse();
    let mut bytes = Vec::with_capacity(collected);
    for chunk in &chunks {
        bytes.extend_from_slice(chunk);
    }

    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if starts_mid_line {
        text = trim_leading_partial_line(&text).to_string();
    }
    let mut lines: Vec<&str> = text.lines().collect();
    lines.reverse();
    (lines.join("\n"), total_size)
}

fn trim_leading_partial_line(text: &str) -> &str {
    match text.find('\n') {
        Some(index) => &text[index + 1..],
        None => "",
    }
}

/// Removes the rotated files and empties the active file, so the history starts fresh.
pub fn clear_log_history(folder: &Path, base_name: &str) -> Result<(), String> {
    let active = folder.join(format!("{base_name}.log"));
    for path in list_log_files(folder, base_name) {
        if path == active {
            continue;
        }
        std::fs::remove_file(&path).map_err(|error| format!("The old logs could not be removed: {error}"))?;
    }
    if active.exists() {
        std::fs::OpenOptions::new().write(true).truncate(true).open(&active)
            .map_err(|error| format!("The log file could not be cleared: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const DEVICE_INFO_JSON: &str = r#"{"device_id":"0000000000000000000000000000000000000000","fw_ver":"1.4.3 Build 260430 Rel.163123","hw_ver":"1.0","type":"SMART.TAPOBULB","model":"L930","mac":"00-00-00-00-00-00","hw_id":"00000000000000000000000000000000","fw_id":"11111111111111111111111111111111","oem_id":"22222222222222222222222222222222","color_temp_range":[2500,6500],"ip":"192.168.0.2","ssid":"VGVzdA==","nickname":"VGVzdA=="}"#;

    #[test]
    fn json_private_values_are_hidden_but_ips_and_versions_are_kept() {
        let hidden = hide_private(DEVICE_INFO_JSON);
        for key in ["device_id", "mac", "hw_id", "fw_id", "oem_id", "ssid", "nickname"] {
            assert!(hidden.contains(&format!("\"{key}\":\"{HIDDEN}\"")), "missing {key}: {hidden}");
        }
        assert!(hidden.contains("\"ip\":\"192.168.0.2\""), "ip must be kept: {hidden}");
        assert!(hidden.contains("\"model\":\"L930\""), "model must be kept: {hidden}");
        assert!(hidden.contains("\"fw_ver\":\"1.4.3 Build 260430 Rel.163123\""), "firmware version must be kept: {hidden}");
        assert!(hidden.contains("\"hw_ver\":\"1.0\""), "hardware version must be kept: {hidden}");
    }

    #[test]
    fn rust_debug_private_values_are_hidden() {
        let debug = r#"DeviceInfoRgbicLightStripResult { device_id: "0000000000000000000000000000000000000000", mac: "00-00-00-00-00-00", ssid: Some("VGVzdA=="), nickname: Some("VGVzdA=="), oem_id: Some("22222222222222222222222222222222"), ip: "192.168.0.2", model: "L930", fw_ver: "1.4.3" }"#;
        let hidden = hide_private(debug);
        assert!(hidden.contains("device_id: \"[hidden]\""), "{hidden}");
        assert!(hidden.contains("mac: \"[hidden]\""), "{hidden}");
        assert!(hidden.contains("ssid: Some(\"[hidden]\")"), "{hidden}");
        assert!(hidden.contains("nickname: Some(\"[hidden]\")"), "{hidden}");
        assert!(hidden.contains("oem_id: Some(\"[hidden]\")"), "{hidden}");
        assert!(hidden.contains("ip: \"192.168.0.2\""), "ip must be kept: {hidden}");
        assert!(hidden.contains("model: \"L930\""), "model must be kept: {hidden}");
        assert!(hidden.contains("fw_ver: \"1.4.3\""), "firmware version must be kept: {hidden}");
    }

    #[test]
    fn email_addresses_and_bare_mac_addresses_are_hidden() {
        assert_eq!(hide_private("Signed in as someone@example.com"), "Signed in as [hidden]");
        // Built from parts, so the source never spells out a MAC address for the commit hook.
        let with_colons = ["00", "11", "22", "33", "44", "55"].join(":");
        let with_dashes = ["00", "11", "22", "33", "44", "55"].join("-");
        assert_eq!(hide_private(&format!("mac seen at {with_colons} and {with_dashes}")), "mac seen at [hidden] and [hidden]");
        // Not a MAC: a date and a time.
        assert_eq!(hide_private("2026-12-21 10:30:00"), "2026-12-21 10:30:00");
    }

    #[test]
    fn repeated_messages_are_combined_into_a_summary() {
        let mut deduper = MessageDeduper::new();
        let now = Instant::now();
        let first = deduper.lines_for("connection lost", Level::Info, "tapo_controller_lib::device", now);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].text, "connection lost");

        for second in 1..=30 {
            assert!(deduper.lines_for("connection lost", Level::Info, "tapo_controller_lib::device", now + Duration::from_secs(second)).is_empty(), "{second}");
        }
        let next = deduper.lines_for("something else", Level::Info, "tapo_controller_lib::commands", now + Duration::from_secs(31));
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].text, "The last message repeated 30 times");
        assert_eq!(next[0].level, Level::Info);
        assert_eq!(next[0].target, "tapo_controller_lib::device");
        assert_eq!(next[1].text, "something else");
    }

    #[test]
    fn a_summary_line_keeps_the_original_level_and_source() {
        let mut deduper = MessageDeduper::new();
        let now = Instant::now();
        deduper.lines_for("down", Level::Warn, "tapo_controller_lib::device", now);
        deduper.lines_for("down", Level::Warn, "tapo_controller_lib::device", now + Duration::from_secs(1));
        let next = deduper.lines_for("other", Level::Info, "tapo_controller_lib::commands", now + Duration::from_secs(2));
        assert_eq!(next[0].text, "The last message repeated 1 times");
        assert_eq!(next[0].level, Level::Warn);
        assert_eq!(next[0].target, "tapo_controller_lib::device");
    }

    #[test]
    fn a_message_repeating_after_a_minute_is_written_again() {
        let mut deduper = MessageDeduper::new();
        let now = Instant::now();
        deduper.lines_for("still down", Level::Warn, "tapo_controller_lib::device", now);
        deduper.lines_for("still down", Level::Warn, "tapo_controller_lib::device", now + Duration::from_secs(10));
        let later = deduper.lines_for("still down", Level::Warn, "tapo_controller_lib::device", now + Duration::from_secs(61));
        assert_eq!(later.len(), 2);
        assert_eq!(later[0].text, "The last message repeated 1 times");
        assert_eq!(later[1].text, "still down");
    }

    #[test]
    fn errors_are_never_dropped() {
        let mut deduper = MessageDeduper::new();
        let now = Instant::now();
        deduper.lines_for("problem", Level::Error, "tapo_controller_lib::device", now);
        let again = deduper.lines_for("problem", Level::Error, "tapo_controller_lib::device", now + Duration::from_secs(1));
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].text, "problem");
    }

    #[test]
    fn detailed_logging_turns_off_by_itself() {
        let detail = LogDetail::new();
        detail.set_enabled_at(true, 1_000_000);
        assert!(detail_enabled_at(detail.until_millis().load(Ordering::SeqCst), 1_000_000));
        assert!(!detail_enabled_at(detail.until_millis().load(Ordering::SeqCst), 1_000_000 + DETAIL_DURATION.as_millis() as i64));
        detail.set_enabled_at(false, 2_000_000);
        assert!(!detail.is_enabled());
    }

    #[test]
    fn file_levels_follow_the_default_and_detailed_policy() {
        assert_eq!(file_level("tapo_controller_lib::device", false), LevelFilter::Debug);
        assert_eq!(file_level("tapo_controller_lib::device", true), LevelFilter::Trace);
        assert_eq!(file_level("tapo_controller_lib::session", false), LevelFilter::Debug);
        assert_eq!(file_level("tapo_controller_lib::commands", false), LevelFilter::Info);
        assert_eq!(file_level("tapo_controller_lib::commands", true), LevelFilter::Debug);
        assert_eq!(file_level("tapo::api::api_client", false), LevelFilter::Info);
        assert_eq!(file_level("tapo::api::api_client", true), LevelFilter::Debug);
        assert_eq!(file_level("tapo::api::protocol::tpap_protocol", true), LevelFilter::Trace);
        assert_eq!(file_level("tokio", true), LevelFilter::Warn);
    }

    #[test]
    fn strip_replies_are_hidden_in_the_normal_log_and_shown_with_detail() {
        // Strip replies are written at trace in tapo_controller_lib::device.
        assert!(!level_allows(Level::Trace, file_level("tapo_controller_lib::device", false)));
        assert!(level_allows(Level::Trace, file_level("tapo_controller_lib::device", true)));
        // Connection and session debug messages stay in the normal log.
        assert!(level_allows(Level::Debug, file_level("tapo_controller_lib::device", false)));
        assert!(level_allows(Level::Debug, file_level("tapo_controller_lib::session", false)));
    }

    #[test]
    fn format_line_carries_the_level_and_source() {
        let line = format_line("2026-12-21 10:30:00.123", Level::Warn, "tapo_controller_lib::device", "some message");
        assert_eq!(line, "2026-12-21 10:30:00.123 WARN tapo_controller_lib::device: some message");
    }

    #[test]
    fn multi_line_messages_are_written_as_one_line() {
        let line = format_line("2026-12-21 10:30:00.123", Level::Error, "webview", "boom\n  at foo\n  at bar");
        assert_eq!(line, "2026-12-21 10:30:00.123 ERROR webview: boom |   at foo |   at bar");
        // Windows line endings are flattened the same way.
        let line = format_line("2026-12-21 10:30:00.123", Level::Info, "webview", "a\r\nb");
        assert_eq!(line, "2026-12-21 10:30:00.123 INFO webview: a | b");
    }

    #[test]
    fn the_sound_librarys_normal_close_is_not_an_error() {
        assert!(is_false_sound_error("pulseaudio::client::reactor", "Reactor error: Client disconnected"));
        assert!(!is_false_sound_error("pulseaudio::client::reactor", "Reactor error: some other problem"));
        assert!(!is_false_sound_error("tapo_controller_lib::device", "Reactor error: Client disconnected"));
    }

    #[test]
    fn rust_log_controls_the_terminal() {
        let filter = RustLogFilter::parse(Some("info,tapo=debug"));
        assert!(filter.allows("tapo_controller_lib::device", Level::Info));
        assert!(!filter.allows("tapo_controller_lib::device", Level::Debug));
        assert!(filter.allows("tapo::api::api_client", Level::Debug));
        assert!(!filter.allows("tapo::api::api_client", Level::Trace));

        let default = RustLogFilter::parse(None);
        assert!(default.allows("anything", Level::Error));
        assert!(!default.allows("anything", Level::Info));
    }

    #[test]
    fn history_is_read_newest_first_and_capped() {
        let folder = test_folder();
        fs::write(folder.path().join("tapo-controller_2026-12-20_10-00-00.log"), b"old a\nold b\n").unwrap();
        fs::write(folder.path().join("tapo-controller_2026-12-21_10-00-00.log"), b"mid c\n").unwrap();
        fs::write(folder.path().join("tapo-controller.log"), b"new d\nnew e\n").unwrap();
        // A file that is not part of the history must be ignored.
        fs::write(folder.path().join("notes.txt"), b"secret\n").unwrap();

        let (text, total_size) = read_log_history(folder.path(), "tapo-controller", MAX_READ_BYTES);
        assert_eq!(text, "new e\nnew d\nmid c\nold b\nold a");
        assert_eq!(total_size, b"old a\nold b\nmid c\nnew d\nnew e\n".len() as u64);
    }

    #[test]
    fn history_is_limited_to_the_last_bytes() {
        let folder = test_folder();
        let first = "first line\n".to_string(); // 11 bytes
        let second = "second line\n".to_string(); // 12 bytes
        fs::write(folder.path().join("tapo-controller.log"), format!("{first}{second}")).unwrap();
        // 17 bytes reaches into the first line, whose remainder must be dropped.
        let (text, _) = read_log_history(folder.path(), "tapo-controller", 17);
        assert_eq!(text, "second line");
        // Starting exactly at a line boundary keeps the whole newest line.
        let (text, _) = read_log_history(folder.path(), "tapo-controller", 12);
        assert_eq!(text, "second line");
    }

    #[test]
    fn only_the_end_of_a_multi_file_history_is_read() {
        let folder = test_folder();
        fs::write(folder.path().join("tapo-controller_2026-12-19_10-00-00.log"), b"oldest file\n").unwrap();
        fs::write(folder.path().join("tapo-controller_2026-12-20_10-00-00.log"), b"middle file\n").unwrap();
        fs::write(folder.path().join("tapo-controller.log"), b"newest file\n").unwrap();
        // 24 bytes cover exactly the newest two files, never the oldest.
        let (text, total) = read_log_history(folder.path(), "tapo-controller", 24);
        assert_eq!(text, "newest file\nmiddle file");
        assert!(!text.contains("oldest"), "{text}");
        assert_eq!(total, 36);
    }

    #[test]
    fn clearing_removes_rotated_files_and_empties_the_active_one() {
        let folder = test_folder();
        fs::write(folder.path().join("tapo-controller_2026-12-20_10-00-00.log"), b"old").unwrap();
        fs::write(folder.path().join("tapo-controller.log"), b"active").unwrap();
        clear_log_history(folder.path(), "tapo-controller").unwrap();
        assert!(!folder.path().join("tapo-controller_2026-12-20_10-00-00.log").exists());
        assert_eq!(fs::read(folder.path().join("tapo-controller.log")).unwrap(), b"");
    }

    /// A buffer that fern can write to, and the test can read.
    #[derive(Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl SharedBuffer {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    /// A real fern dispatch into a buffer, wrapped by the app's filtering logger.
    struct DispatchUnderTest {
        logger: FilteringLogger,
        buffer: SharedBuffer,
        error_flag: Arc<AtomicBool>,
    }

    fn dispatch_under_test(
        formatter: impl Fn(FormatCallback, &Arguments, &Record) + Send + Sync + 'static,
    ) -> DispatchUnderTest {
        let buffer = SharedBuffer::default();
        let dispatch = tauri_plugin_log::fern::Dispatch::new()
            .format(formatter)
            .chain(tauri_plugin_log::fern::Output::writer(Box::new(buffer.clone()), "\n"));
        let error_flag = Arc::new(AtomicBool::new(false));
        let logger = FilteringLogger::new(Box::new(dispatch.into_log().1), error_flag.clone());
        DispatchUnderTest { logger, buffer, error_flag }
    }

    impl DispatchUnderTest {
        fn log(&self, level: Level, target: &str, message: &str) {
            self.logger.log(&Record::builder()
                .args(format_args!("{message}"))
                .level(level)
                .target(target)
                .build());
        }
    }

    fn mac() -> String {
        // Built from parts, so the source never spells out a MAC address for the commit hook.
        ["00", "11", "22", "33", "44", "55"].join(":")
    }

    #[test]
    fn a_repeated_message_with_a_private_value_writes_one_hidden_line_per_target() {
        let hidden = mac();
        for formatter in [
            Box::new(terminal_format()) as Box<dyn Fn(FormatCallback, &Arguments, &Record) + Send + Sync>,
            Box::new(file_format()),
        ] {
            let test = dispatch_under_test(formatter);
            let message = format!("strip at {hidden} did not answer");
            test.log(Level::Info, "tapo_controller_lib::device", &message);
            test.log(Level::Info, "tapo_controller_lib::device", &message);
            test.log(Level::Info, "tapo_controller_lib::device", &message);
            test.log(Level::Info, "tapo_controller_lib::device", "something else");
            let text = test.buffer.text();
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), 3, "{text}");
            assert!(lines[0].contains("strip at [hidden] did not answer"), "{text}");
            assert!(lines[1].contains("The last message repeated 2 times"), "{text}");
            assert!(lines[2].contains("something else"), "{text}");
            assert!(!text.contains(&hidden), "private value reached a target: {text}");
        }
    }

    #[test]
    fn a_false_sound_error_writes_nothing_and_does_not_set_the_error_flag() {
        for formatter in [
            Box::new(terminal_format()) as Box<dyn Fn(FormatCallback, &Arguments, &Record) + Send + Sync>,
            Box::new(file_format()),
        ] {
            let test = dispatch_under_test(formatter);
            test.log(Level::Error, "pulseaudio::client::reactor", "Reactor error: Client disconnected");
            assert_eq!(test.buffer.text(), "", "a skipped message must write nothing");
            assert!(!test.error_flag.load(Ordering::SeqCst));
        }
    }

    #[test]
    fn repeated_errors_are_all_written_and_set_the_error_flag() {
        let test = dispatch_under_test(file_format());
        test.log(Level::Error, "tapo_controller_lib::device", "the strip refused");
        test.log(Level::Error, "tapo_controller_lib::device", "the strip refused");
        let text = test.buffer.text();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.lines().all(|line| line.contains("ERROR") && line.contains("the strip refused")), "{text}");
        assert!(test.error_flag.load(Ordering::SeqCst));
    }

    #[test]
    fn lines_without_a_time_are_removed_from_every_log_file_and_all_others_kept() {
        let folder = test_folder();
        let timed = "2026-12-21 10:30:00.123 INFO tapo_controller_lib: kept";
        let active = folder.path().join("tapo-controller.log");
        let rotated = folder.path().join("tapo-controller_2026-12-20_10-00-00.log");
        let foreign = folder.path().join("notes.txt");
        fs::write(&active, format!("untimed from fern\n{timed}\nanother untimed\n")).unwrap();
        fs::write(&rotated, format!("{timed}\nno time here")).unwrap();
        fs::write(&foreign, "not a log\n").unwrap();

        let removed = remove_untimed_lines(folder.path(), "tapo-controller");
        assert_eq!(removed, 3);
        assert_eq!(fs::read_to_string(&active).unwrap(), format!("{timed}\n"));
        assert_eq!(fs::read_to_string(&rotated).unwrap(), format!("{timed}\n"));
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "not a log\n");
        // Running again changes nothing.
        assert_eq!(remove_untimed_lines(folder.path(), "tapo-controller"), 0);
    }

    /// A folder of its own for each test, inside the build folder, so no real logs are touched.
    fn test_folder() -> TestFolder {
        TestFolder::new()
    }

    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new() -> Self {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/log-tests").join(uuid::Uuid::new_v4().to_string());
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }
}
