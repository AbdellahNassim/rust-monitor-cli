use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{
    Components, CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessesToUpdate, System,
};

use crate::cli::{Resource, SortKey};
use crate::format::percent_of;
use crate::gpu::{self, GpuSnapshot};

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub collected_at_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemorySnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disks: Option<Vec<DiskSnapshot>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<Vec<NetworkSnapshot>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processes: Option<Vec<ProcessSnapshot>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temps: Option<TempsSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuSnapshot {
    pub global_usage_percent: f32,
    pub brand: String,
    pub frequency_mhz: u64,
    pub logical_cores: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_cores: Option<usize>,
    pub cores: Vec<CpuCoreSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuCoreSnapshot {
    pub name: String,
    pub usage_percent: f32,
    pub frequency_mhz: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemorySnapshot {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f32,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_usage_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskSnapshot {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub kind: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f32,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkSnapshot {
    pub interface: String,
    pub received_bytes: u64,
    pub transmitted_bytes: u64,
    pub received_bytes_per_sec: f64,
    pub transmitted_bytes_per_sec: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessSnapshot {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kernel_version: Option<String>,
    pub cpu_arch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    pub uptime_secs: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_average: Option<LoadAverageSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadAverageSnapshot {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TempsSnapshot {
    pub sensors: Vec<SensorSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SensorSnapshot {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_celsius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_celsius: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct CollectWant {
    pub cpu: bool,
    pub memory: bool,
    pub disk: bool,
    pub network: bool,
    pub processes: bool,
    pub info: bool,
    pub temps: bool,
    pub gpu: bool,
}

impl CollectWant {
    pub fn none() -> Self {
        Self {
            cpu: false,
            memory: false,
            disk: false,
            network: false,
            processes: false,
            info: false,
            temps: false,
            gpu: false,
        }
    }

    pub fn all() -> Self {
        Self {
            cpu: true,
            memory: true,
            disk: true,
            network: true,
            processes: true,
            info: true,
            temps: true,
            gpu: true,
        }
    }

    pub fn from_resource(resource: &Resource) -> Self {
        match resource {
            Resource::All => Self::all(),
            Resource::Cpu => Self {
                cpu: true,
                ..Self::none()
            },
            Resource::Memory => Self {
                memory: true,
                ..Self::none()
            },
            Resource::Disk => Self {
                disk: true,
                ..Self::none()
            },
            Resource::Network => Self {
                network: true,
                ..Self::none()
            },
            Resource::Processes => Self {
                processes: true,
                ..Self::none()
            },
            Resource::Info => Self {
                info: true,
                ..Self::none()
            },
            Resource::Temps => Self {
                temps: true,
                ..Self::none()
            },
            Resource::Gpu => Self {
                gpu: true,
                ..Self::none()
            },
        }
    }

    fn needs_delta(self) -> bool {
        self.cpu || self.processes || self.network
    }
}

pub struct Collector {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    primed: bool,
    last_sample: Option<Instant>,
}

impl Collector {
    pub fn new() -> Self {
        Self {
            sys: System::new(),
            disks: Disks::new(),
            networks: Networks::new(),
            components: Components::new(),
            primed: false,
            last_sample: None,
        }
    }

    pub fn collect(&mut self, want: CollectWant, top: usize, sort: SortKey) -> Snapshot {
        if want.needs_delta() && !self.primed {
            self.refresh(want);
            self.last_sample = Some(Instant::now());
            thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            self.primed = true;
        }

        self.refresh(want);
        let elapsed = self
            .last_sample
            .map(|t| t.elapsed().as_secs_f64())
            .filter(|s| *s > 0.0)
            .unwrap_or_else(|| sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.as_secs_f64());
        self.last_sample = Some(Instant::now());
        self.primed = true;

        Snapshot {
            collected_at_unix: unix_now(),
            cpu: want.cpu.then(|| collect_cpu(&self.sys)),
            memory: want.memory.then(|| collect_memory(&self.sys)),
            disks: want.disk.then(|| collect_disks(&self.disks)),
            network: want.network.then(|| collect_network(&self.networks, elapsed)),
            processes: want
                .processes
                .then(|| collect_processes(&self.sys, top, sort)),
            system: want.info.then(collect_system),
            temps: want.temps.then(|| collect_temps(&self.components)),
            gpu: want.gpu.then(gpu::collect_gpus),
        }
    }

    fn refresh(&mut self, want: CollectWant) {
        if want.cpu {
            if self.sys.cpus().is_empty() {
                self.sys.refresh_cpu_list(CpuRefreshKind::everything());
            }
            self.sys.refresh_cpu_all();
        }
        if want.memory {
            self.sys.refresh_memory_specifics(MemoryRefreshKind::everything());
        }
        if want.processes {
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
        }
        if want.disk {
            self.disks.refresh(true);
        }
        if want.network {
            self.networks.refresh(true);
        }
        if want.temps {
            self.components.refresh(true);
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn collect_cpu(sys: &System) -> CpuSnapshot {
    let cores: Vec<CpuCoreSnapshot> = sys
        .cpus()
        .iter()
        .map(|cpu| CpuCoreSnapshot {
            name: cpu.name().to_string(),
            usage_percent: cpu.cpu_usage(),
            frequency_mhz: cpu.frequency(),
        })
        .collect();

    let brand = sys
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let frequency_mhz = sys.cpus().first().map(|cpu| cpu.frequency()).unwrap_or(0);

    CpuSnapshot {
        global_usage_percent: sys.global_cpu_usage(),
        brand,
        frequency_mhz,
        logical_cores: sys.cpus().len(),
        physical_cores: System::physical_core_count(),
        cores,
    }
}

fn collect_memory(sys: &System) -> MemorySnapshot {
    let total = sys.total_memory();
    let used = sys.used_memory();
    let swap_total = sys.total_swap();
    let swap_used = sys.used_swap();
    MemorySnapshot {
        total_bytes: total,
        used_bytes: used,
        available_bytes: sys.available_memory(),
        usage_percent: percent_of(used, total),
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_usage_percent: percent_of(swap_used, swap_total),
    }
}

fn collect_disks(disks: &Disks) -> Vec<DiskSnapshot> {
    let mut rows: Vec<DiskSnapshot> = disks
        .iter()
        .filter(|disk| disk.total_space() > 0)
        .map(|disk| {
            let total = disk.total_space();
            let available = disk.available_space();
            let used = total.saturating_sub(available);
            DiskSnapshot {
                name: disk.name().to_string_lossy().into_owned(),
                mount_point: disk.mount_point().to_string_lossy().into_owned(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
                kind: format!("{:?}", disk.kind()),
                total_bytes: total,
                used_bytes: used,
                available_bytes: available,
                usage_percent: percent_of(used, total),
                removable: disk.is_removable(),
            }
        })
        .collect();
    rows.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    rows
}

fn collect_network(networks: &Networks, elapsed_secs: f64) -> Vec<NetworkSnapshot> {
    let mut rows: Vec<NetworkSnapshot> = networks
        .iter()
        .map(|(name, data)| NetworkSnapshot {
            interface: name.clone(),
            received_bytes: data.total_received(),
            transmitted_bytes: data.total_transmitted(),
            received_bytes_per_sec: data.received() as f64 / elapsed_secs,
            transmitted_bytes_per_sec: data.transmitted() as f64 / elapsed_secs,
        })
        .collect();
    rows.sort_by(|a, b| a.interface.cmp(&b.interface));
    rows
}

fn collect_processes(sys: &System, top: usize, sort: SortKey) -> Vec<ProcessSnapshot> {
    let processes = sys.processes().iter().map(|(pid, process)| ProcessSnapshot {
        pid: pid.as_u32(),
        name: process.name().to_string_lossy().into_owned(),
        cpu_percent: process.cpu_usage(),
        memory_bytes: process.memory(),
    });
    sort_and_take(processes, sort, top)
}

pub fn sort_and_take<I>(processes: I, sort: SortKey, top: usize) -> Vec<ProcessSnapshot>
where
    I: IntoIterator<Item = ProcessSnapshot>,
{
    let mut processes: Vec<ProcessSnapshot> = processes.into_iter().collect();
    match sort {
        SortKey::Cpu => processes.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.pid.cmp(&b.pid))
        }),
        SortKey::Memory => processes.sort_by(|a, b| {
            b.memory_bytes
                .cmp(&a.memory_bytes)
                .then_with(|| a.pid.cmp(&b.pid))
        }),
    }
    processes.truncate(top);
    processes
}

fn collect_system() -> SystemSnapshot {
    let load_average = {
        #[cfg(windows)]
        {
            None
        }
        #[cfg(not(windows))]
        {
            let load = System::load_average();
            Some(LoadAverageSnapshot {
                one: load.one,
                five: load.five,
                fifteen: load.fifteen,
            })
        }
    };

    SystemSnapshot {
        name: System::name(),
        os_version: System::long_os_version().or_else(System::os_version),
        kernel_version: System::kernel_version(),
        cpu_arch: System::cpu_arch(),
        hostname: System::host_name(),
        uptime_secs: System::uptime(),
        load_average,
    }
}

fn collect_temps(components: &Components) -> TempsSnapshot {
    let sensors: Vec<SensorSnapshot> = components
        .iter()
        .map(|component| SensorSnapshot {
            label: component.label().to_string(),
            temperature_celsius: component.temperature().filter(|t| t.is_finite()),
            max_celsius: component.max().filter(|t| t.is_finite()),
        })
        .filter(|s| s.temperature_celsius.is_some() || !s.label.is_empty())
        .collect();

    let has_readings = sensors.iter().any(|s| s.temperature_celsius.is_some());
    let note = if sensors.is_empty() || !has_readings {
        Some(
            "Temperature sensors are unavailable on this system (common on Windows without extra drivers)."
                .to_string(),
        )
    } else {
        None
    };

    TempsSnapshot { sensors, note }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, name: &str, cpu: f32, mem: u64) -> ProcessSnapshot {
        ProcessSnapshot {
            pid,
            name: name.to_string(),
            cpu_percent: cpu,
            memory_bytes: mem,
        }
    }

    #[test]
    fn sort_and_take_by_cpu() {
        let ranked = sort_and_take(
            vec![
                proc(1, "low", 1.0, 999),
                proc(2, "high", 80.0, 10),
                proc(3, "mid", 20.0, 50),
            ],
            SortKey::Cpu,
            2,
        );
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].name, "high");
        assert_eq!(ranked[1].name, "mid");
    }

    #[test]
    fn sort_and_take_by_memory() {
        let ranked = sort_and_take(
            vec![
                proc(1, "tiny", 90.0, 100),
                proc(2, "huge", 1.0, 8_000),
                proc(3, "mid", 5.0, 400),
            ],
            SortKey::Memory,
            1,
        );
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].name, "huge");
    }

    #[test]
    fn sort_and_take_empty() {
        let ranked = sort_and_take(Vec::new(), SortKey::Cpu, 10);
        assert!(ranked.is_empty());
    }
}
