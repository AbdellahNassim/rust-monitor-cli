mod cli;
mod collect;
mod format;
mod gpu;
mod output;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;

use cli::{Cli, Resource};
use collect::{CollectWant, Collector};

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    if cli.interval <= 0.0 {
        return Err("--interval must be greater than 0".into());
    }
    if cli.top == 0 {
        return Err("--top must be at least 1".into());
    }

    let resource = Resource::or_all(cli.resource.as_ref());
    let want = CollectWant::from_resource(&resource);
    let mut collector = Collector::new();

    let running = Arc::new(AtomicBool::new(true));
    if cli.watch {
        let flag = Arc::clone(&running);
        ctrlc::set_handler(move || {
            flag.store(false, Ordering::SeqCst);
        })?;
    }

    while running.load(Ordering::SeqCst) {
        let snapshot = collector.collect(want, cli.top, cli.sort);
        output::render(&snapshot, cli.json, cli.watch)?;
        if !cli.watch {
            break;
        }
        sleep_interruptible(Duration::from_secs_f64(cli.interval), &running)?;
    }

    Ok(())
}

fn sleep_interruptible(total: Duration, running: &AtomicBool) -> io::Result<()> {
    let start = Instant::now();
    while running.load(Ordering::SeqCst) && start.elapsed() < total {
        let remaining = total.saturating_sub(start.elapsed());
        thread::sleep(remaining.min(Duration::from_millis(100)));
    }
    Ok(())
}
