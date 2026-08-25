use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "monitor",
    version,
    about = "Cross-platform CLI resource monitor",
    arg_required_else_help = false
)]
pub struct Cli {
    #[command(subcommand)]
    pub resource: Option<Resource>,

    /// Machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,

    /// Reprint snapshots until Ctrl+C
    #[arg(long, global = true)]
    pub watch: bool,

    /// Watch interval in seconds
    #[arg(long, global = true, default_value_t = 2.0)]
    pub interval: f64,

    /// Number of processes to show
    #[arg(long, global = true, default_value_t = 10)]
    pub top: usize,

    /// Process sort key
    #[arg(long, global = true, value_enum, default_value_t = SortKey::Cpu)]
    pub sort: SortKey,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Resource {
    /// CPU usage and per-core stats
    Cpu,
    /// RAM and swap
    Memory,
    /// Mounted disks
    Disk,
    /// Network interfaces and throughput
    Network,
    /// Top processes
    Processes,
    /// OS, hostname, uptime, and load average
    Info,
    /// Hardware temperatures (best-effort)
    Temps,
    /// GPU stats (best-effort)
    Gpu,
    /// Full snapshot (default)
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortKey {
    Cpu,
    Memory,
}

impl Resource {
    pub fn or_all(resource: Option<&Resource>) -> Resource {
        resource.cloned().unwrap_or(Resource::All)
    }
}
