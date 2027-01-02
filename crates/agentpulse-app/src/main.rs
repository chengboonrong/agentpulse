rust_i18n::i18n!("locales", fallback = "en");

mod antigravity;
#[expect(clippy::disallowed_types, reason = "runs on the collector thread")]
mod cleanup;
#[expect(clippy::disallowed_types, reason = "owns the history")]
mod collector;
mod desktop_strip;
mod format;
mod hub;
mod localization;
mod menubar;
mod phones;
mod settings;
mod tidy;
mod ui;
mod updates;
mod widget_export;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use agentpulse_core::{AgentAdapter, ProcessIdentity};
use agentpulse_cost::PriceBook;
use agentpulse_process::{Pressure, ProcDetails, Signal};
#[expect(
    clippy::disallowed_types,
    reason = "opened here, then moved into the collector"
)]
use agentpulse_storage::Store;
use agentpulse_telemetry::{
    ClaudeCodeAdapter, CodexAdapter, CopilotAdapter, GeminiAdapter, GooseAdapter, GrokAdapter,
    OpenCodeAdapter, QwenAdapter,
};
use anyhow::{Context, bail};
use cleanup::{Host, SystemHost};
use collector::Collector;
use settings::Cleanup;
use tracing_subscriber::filter::LevelFilter;

const USAGE: &str = "usage: agentpulse [--dump | --bench]";

// Keep the cause for classification, but never render SQL, private values or
// an anyhow backtrace for a localized startup error, even in a debug shell.
#[derive(Debug)]
struct LaunchMessage(String);

impl std::fmt::Display for LaunchMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            if let Some(message) = err.downcast_ref::<LaunchMessage>() {
                eprintln!("{message}");
            } else {
                eprintln!("Error: {err:?}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    localization::initialize();
    let level = std::env::var("AGENTPULSE_LOG")
        .ok()
        .and_then(|v| v.parse::<LevelFilter>().ok())
        .unwrap_or(LevelFilter::INFO);
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_max_level(level)
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => gui(ui::Options::default()),
        ["--dump"] => dump(),
        ["--bench"] => bench(),
        ["--widget-placeholder"] => widget_export::print_placeholder(),
        #[cfg(feature = "screenshot")]
        ["--menubar-preview", dir] => menubar::preview(std::path::Path::new(dir)),
        #[cfg(feature = "screenshot")]
        ["--screenshot", dir, ref rest @ ..] => gui(ui::Options::screenshot(dir, rest)?),
        #[cfg(feature = "e2e")]
        ["--phone-e2e", relay] => phones::e2e::run(&data_dir()?, relay),
        _ => bail!(USAGE),
    }
}

fn data_dir() -> anyhow::Result<PathBuf> {
    if let Some(d) = std::env::var_os("AGENTPULSE_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(d));
    }
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join("Library/Application Support/AgentPulse"))
}

fn startup_error(err: anyhow::Error, message: String, interactive: bool) -> anyhow::Error {
    if interactive {
        agentpulse_platform_macos::startup_alert(&message, &rust_i18n::t!("common.quit"));
    }
    err.context(LaunchMessage(message))
}

fn after_upgrade(
    err: anyhow::Error,
    backup: Option<&std::path::Path>,
    interactive: bool,
) -> anyhow::Error {
    use agentpulse_storage::{BackupReceipt, OpenIssue};
    let Some(path) = backup else {
        return err;
    };
    let err = err.context(BackupReceipt::Upgraded(path.to_owned()));
    let message = match OpenIssue::classify(&err) {
        OpenIssue::Busy | OpenIssue::Space | OpenIssue::Invalid | OpenIssue::Access => {
            localization::history_error(&err, path)
        }
        _ => format!(
            "{} {}",
            rust_i18n::t!("backup.startup"),
            localization::backup_saved(path)
        ),
    };
    startup_error(err, message, interactive)
}

#[expect(
    clippy::disallowed_types,
    reason = "opened here, then moved into the collector"
)]
fn open_collector(interactive: bool) -> anyhow::Result<(Collector, Option<PathBuf>)> {
    let dir = data_dir()?;
    let (store, backup) = Store::open_with_backup(&dir.join("agentpulse.db")).map_err(|err| {
        let message = localization::history_error(&err, &dir);
        startup_error(err, message, interactive)
    })?;
    let collector = prepare_collector(store, &dir)
        .map_err(|err| after_upgrade(err, backup.as_deref(), interactive))?;
    Ok((collector, backup))
}

#[expect(
    clippy::disallowed_types,
    reason = "opened here, then moved into the collector"
)]
fn prepare_collector(store: Store, dir: &std::path::Path) -> anyhow::Result<Collector> {
    let mut errors = Vec::new();
    let prices = PriceBook::load(&dir.join("pricing.toml")).unwrap_or_else(|e| {
        tracing::warn!(error = %format!("{e:#}"), "using built-in prices");
        errors.push(
            rust_i18n::t!("common.price_table_ignored", error = format!("{e:#}")).to_string(),
        );
        PriceBook::builtin()
    });
    let root = ClaudeCodeAdapter::default_root().context("cannot locate ~/.claude")?;
    let mut adapters: Vec<Box<dyn AgentAdapter>> = vec![Box::new(ClaudeCodeAdapter::new(root))];
    // No home directory means no ~/.codex either: nothing to watch, not an error.
    adapters.extend(
        CodexAdapter::default_root()
            .map(|r| Box::new(CodexAdapter::new(r)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        GrokAdapter::default_root().map(|r| Box::new(GrokAdapter::new(r)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        OpenCodeAdapter::default_root()
            .map(|r| Box::new(OpenCodeAdapter::new(r)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        QwenAdapter::default_root()
            .map(|root| Box::new(QwenAdapter::new(root)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        GeminiAdapter::default_root()
            .map(|root| Box::new(GeminiAdapter::new(root)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        CopilotAdapter::default_root()
            .map(|root| Box::new(CopilotAdapter::new(root)) as Box<dyn AgentAdapter>),
    );
    adapters.extend(
        GooseAdapter::default_root()
            .map(|db| Box::new(GooseAdapter::new(db)) as Box<dyn AgentAdapter>),
    );
    let mut collector = Collector::new(adapters, store, prices, errors)?;
    if let Some(root) = ClaudeCodeAdapter::default_root() {
        collector.replay_prices(ClaudeCodeAdapter::price_replay(root));
    }
    if let Some(root) = CodexAdapter::default_root() {
        collector.replay_prices(CodexAdapter::price_replay(root));
    }
    Ok(collector)
}

fn cli_collector() -> anyhow::Result<Collector> {
    let (collector, backup) = open_collector(false)?;
    if let Some(path) = backup {
        eprintln!("{}", localization::backup_saved(&path));
    }
    Ok(collector)
}

fn gui(options: ui::Options) -> anyhow::Result<()> {
    // A screenshot run never signals or notifies, and no clock reaches a warning or an
    // end. It still writes to the database: it records agents' children and sets
    // ended_at on those whose agent is gone.
    #[cfg(feature = "screenshot")]
    let inert = options.screenshot_dir.is_some();
    #[cfg(not(feature = "screenshot"))]
    let inert = false;
    let (host, cleanup): (Box<dyn Host + Send>, _) = if inert {
        (
            Box::new(InertHost(SystemHost::default())),
            Some(INERT_CLEANUP),
        )
    } else {
        (Box::new(SystemHost::default()), None)
    };
    let (tx, rx) = async_channel::bounded(1);
    let (command_tx, command_rx) = std::sync::mpsc::channel();
    let dir = data_dir()?;
    let settings = settings::Settings::load(&dir);
    let widgets = widget_export::WidgetExporter::detect(settings.clone());
    let phones = phones::PhoneLink::spawn(&dir, settings.clone())?;
    let (collector, backup) = open_collector(!inert)?;
    collector::spawn(
        collector,
        tx,
        command_rx,
        settings.clone(),
        widgets,
        Some(phones.clone()),
        host,
        cleanup,
    )
    .map_err(|err| after_upgrade(err.into(), backup.as_deref(), !inert))?;
    let backup = backup.as_deref().map(localization::backup_saved);
    ui::run(rx, command_tx, options, settings, phones, backup);
    Ok(())
}

fn dump() -> anyhow::Result<()> {
    let mut c = cli_collector()?;
    let start = Instant::now();
    while c.tick().indexing {}
    let took = start.elapsed();
    let i = c.ingested;
    eprintln!(
        "backfill: {:.2} s, {} files, {} bytes read, {} events ingested",
        took.as_secs_f64(),
        i.files,
        i.bytes,
        i.events
    );
    // CPU needs a second process sample, and samples are at least PROCESS_INTERVAL apart.
    thread::sleep(collector::PROCESS_INTERVAL + Duration::from_millis(200));
    println!("{}", serde_json::to_string_pretty(&c.tick())?);
    Ok(())
}

/// (user + system CPU time, peak resident bytes) of this process.
fn own_usage() -> (Duration, u64) {
    // SAFETY: rusage is plain data and getrusage only writes into it.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    let tv = |t: libc::timeval| Duration::new(t.tv_sec as u64, t.tv_usec as u32 * 1000);
    // macOS reports ru_maxrss in bytes.
    (tv(ru.ru_utime) + tv(ru.ru_stime), ru.ru_maxrss as u64)
}

/// Clean-up settings under which no clock starts: no process is warned about or ended.
const INERT_CLEANUP: Cleanup = Cleanup {
    warn_after_hours: u32::MAX,
    clean_after_hours: u32::MAX,
    auto_clean: false,
};

/// Observes the system like the app, but never signals or notifies.
struct InertHost(SystemHost);

impl Host for InertHost {
    fn details(&self, p: ProcessIdentity) -> Option<ProcDetails> {
        self.0.details(p)
    }
    fn signal(&mut self, _: ProcessIdentity, _: Signal) -> bool {
        false
    }
    fn notify(&mut self, _: &str, _: &str) {}
    fn memory(&self) -> (Option<Pressure>, Option<u64>) {
        self.0.memory()
    }
    fn my_uid(&self) -> u32 {
        self.0.my_uid()
    }
}

fn bench() -> anyhow::Result<()> {
    let mut c = cli_collector()?;
    while c.tick().indexing {}
    const TICKS: u32 = 20;
    // Clean-up runs as in the app, but no clock starts and nothing is signalled or notified.
    let cfg = INERT_CLEANUP;
    let mut host = InertHost(SystemHost::default());
    let (cpu_before, _) = own_usage();
    let start = Instant::now();
    let mut ticks = Vec::new();
    for _ in 0..TICKS {
        let t = Instant::now();
        c.tick_with(Some((&cfg, &mut host)));
        ticks.push(t.elapsed());
        thread::sleep(Duration::from_secs(1));
    }
    let wall = start.elapsed();
    let (cpu_after, peak_rss) = own_usage();
    let cpu = cpu_after - cpu_before;
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let avg = ticks.iter().copied().sum::<Duration>() / TICKS;
    let max = ticks.iter().copied().max().unwrap_or_default();
    println!(
        "ticks:          {TICKS}, 1 s apart, over {:.3} s",
        wall.as_secs_f64()
    );
    println!(
        "tick duration:  avg {:.3} ms, max {:.3} ms",
        ms(avg),
        ms(max)
    );
    println!(
        "own CPU time:   {:.3} ms (user+system), {:.3}% of one core",
        ms(cpu),
        cpu.as_secs_f64() / wall.as_secs_f64() * 100.0
    );
    println!(
        "peak RSS:       {} bytes ({})",
        peak_rss,
        format::bytes(peak_rss)
    );
    Ok(())
}
