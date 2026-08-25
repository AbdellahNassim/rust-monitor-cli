use std::io::{self, IsTerminal, Write};

use colored::Colorize;
use comfy_table::presets::UTF8_FULL;
use comfy_table::{Cell, Color, ContentArrangement, Table};

use crate::collect::{
    CpuSnapshot, DiskSnapshot, MemorySnapshot, NetworkSnapshot, ProcessSnapshot, SensorSnapshot,
    Snapshot, SystemSnapshot, TempsSnapshot,
};
use crate::format::{bytes, bytes_per_sec, duration_secs, percent, usage_bar};
use crate::gpu::{GpuDevice, GpuSnapshot};

pub fn render(snapshot: &Snapshot, json: bool, watch: bool) -> io::Result<()> {
    if json {
        if watch {
            serde_json::to_writer(io::stdout(), snapshot)?;
            println!();
        } else {
            serde_json::to_writer_pretty(io::stdout(), snapshot)?;
            println!();
        }
        return Ok(());
    }

    if watch {
        clear_screen();
    }

    if let Some(cpu) = &snapshot.cpu {
        print_cpu(cpu);
    }
    if let Some(memory) = &snapshot.memory {
        print_memory(memory);
    }
    if let Some(disks) = &snapshot.disks {
        print_disks(disks);
    }
    if let Some(network) = &snapshot.network {
        print_network(network);
    }
    if let Some(processes) = &snapshot.processes {
        print_processes(processes);
    }
    if let Some(system) = &snapshot.system {
        print_system(system);
    }
    if let Some(temps) = &snapshot.temps {
        print_temps(temps);
    }
    if let Some(gpu) = &snapshot.gpu {
        print_gpu(gpu);
    }
    println!();
    io::stdout().flush()
}

fn clear_screen() {
    print!("\x1B[2J\x1B[H");
    let _ = io::stdout().flush();
}

fn print_cpu(cpu: &CpuSnapshot) {
    section("CPU");
    println!(
        "  {}  {}  {}  {} logical / {} physical  {} MHz",
        usage_bar(cpu.global_usage_percent, 20).color(usage_color(cpu.global_usage_percent)),
        percent(cpu.global_usage_percent).bold(),
        cpu.brand,
        cpu.logical_cores,
        cpu.physical_cores
            .map(|n| n.to_string())
            .unwrap_or_else(|| "n/a".to_string()),
        cpu.frequency_mhz
    );

    let mut table = new_table();
    table.set_header(vec!["Core", "Usage", "Frequency"]);
    for core in &cpu.cores {
        table.add_row(vec![
            Cell::new(&core.name),
            usage_cell(core.usage_percent),
            Cell::new(format!("{} MHz", core.frequency_mhz)),
        ]);
    }
    println!("{table}");
}

fn print_memory(memory: &MemorySnapshot) {
    section("Memory");
    println!(
        "  RAM  {}  {}  {} used / {} total  ({} available)",
        usage_bar(memory.usage_percent, 20).color(usage_color(memory.usage_percent)),
        percent(memory.usage_percent).bold(),
        bytes(memory.used_bytes),
        bytes(memory.total_bytes),
        bytes(memory.available_bytes)
    );
    println!(
        "  Swap {}  {}  {} used / {} total",
        usage_bar(memory.swap_usage_percent, 20).color(usage_color(memory.swap_usage_percent)),
        percent(memory.swap_usage_percent).bold(),
        bytes(memory.swap_used_bytes),
        bytes(memory.swap_total_bytes)
    );
}

fn print_disks(disks: &[DiskSnapshot]) {
    section("Disks");
    if disks.is_empty() {
        println!("  No disks reported.");
        return;
    }
    let mut table = new_table();
    table.set_header(vec![
        "Mount",
        "Name",
        "FS",
        "Kind",
        "Used",
        "Total",
        "Usage",
    ]);
    for disk in disks {
        table.add_row(vec![
            Cell::new(&disk.mount_point),
            Cell::new(&disk.name),
            Cell::new(&disk.file_system),
            Cell::new(&disk.kind),
            Cell::new(bytes(disk.used_bytes)),
            Cell::new(bytes(disk.total_bytes)),
            usage_cell(disk.usage_percent),
        ]);
    }
    println!("{table}");
}

fn print_network(network: &[NetworkSnapshot]) {
    section("Network");
    if network.is_empty() {
        println!("  No network interfaces reported.");
        return;
    }
    let mut table = new_table();
    table.set_header(vec!["Interface", "Rx total", "Tx total", "Rx/s", "Tx/s"]);
    for iface in network {
        table.add_row(vec![
            Cell::new(&iface.interface),
            Cell::new(bytes(iface.received_bytes)),
            Cell::new(bytes(iface.transmitted_bytes)),
            Cell::new(bytes_per_sec(iface.received_bytes_per_sec)),
            Cell::new(bytes_per_sec(iface.transmitted_bytes_per_sec)),
        ]);
    }
    println!("{table}");
}

fn print_processes(processes: &[ProcessSnapshot]) {
    section("Top processes");
    if processes.is_empty() {
        println!("  No processes reported.");
        return;
    }
    let mut table = new_table();
    table.set_header(vec!["PID", "Name", "CPU", "Memory"]);
    for proc in processes {
        table.add_row(vec![
            Cell::new(proc.pid),
            Cell::new(&proc.name),
            usage_cell(proc.cpu_percent),
            Cell::new(bytes(proc.memory_bytes)),
        ]);
    }
    println!("{table}");
}

fn print_system(system: &SystemSnapshot) {
    section("System");
    let mut table = new_table();
    table.set_header(vec!["Field", "Value"]);
    add_kv(
        &mut table,
        "OS",
        system
            .name
            .as_deref()
            .unwrap_or("unknown"),
    );
    if let Some(version) = &system.os_version {
        add_kv(&mut table, "Version", version);
    }
    if let Some(kernel) = &system.kernel_version {
        add_kv(&mut table, "Kernel", kernel);
    }
    add_kv(&mut table, "Arch", &system.cpu_arch);
    add_kv(
        &mut table,
        "Hostname",
        system.hostname.as_deref().unwrap_or("unknown"),
    );
    add_kv(&mut table, "Uptime", &duration_secs(system.uptime_secs));
    match &system.load_average {
        Some(load) => add_kv(
            &mut table,
            "Load average",
            &format!("{:.2} {:.2} {:.2}", load.one, load.five, load.fifteen),
        ),
        None => add_kv(&mut table, "Load average", "n/a"),
    }
    println!("{table}");
}

fn print_temps(temps: &TempsSnapshot) {
    section("Temperatures");
    let readings: Vec<&SensorSnapshot> = temps
        .sensors
        .iter()
        .filter(|s| s.temperature_celsius.is_some())
        .collect();
    if readings.is_empty() {
        println!(
            "  {}",
            temps
                .note
                .as_deref()
                .unwrap_or("No temperature sensors available.")
        );
        return;
    }
    let mut table = new_table();
    table.set_header(vec!["Sensor", "Temp", "Max"]);
    for sensor in readings {
        table.add_row(vec![
            Cell::new(&sensor.label),
            Cell::new(
                sensor
                    .temperature_celsius
                    .map(|t| format!("{t:.1} °C"))
                    .unwrap_or_else(|| "n/a".to_string()),
            ),
            Cell::new(
                sensor
                    .max_celsius
                    .map(|t| format!("{t:.1} °C"))
                    .unwrap_or_else(|| "n/a".to_string()),
            ),
        ]);
    }
    println!("{table}");
    if let Some(note) = &temps.note {
        println!("  {note}");
    }
}

fn print_gpu(gpu: &GpuSnapshot) {
    section("GPU");
    if gpu.devices.is_empty() {
        println!(
            "  {}",
            gpu.note
                .as_deref()
                .unwrap_or("GPU stats are unavailable.")
        );
        return;
    }
    let mut table = new_table();
    table.set_header(vec!["Name", "Util", "VRAM", "Temp", "Driver", "Source"]);
    for device in &gpu.devices {
        table.add_row(gpu_row(device));
    }
    println!("{table}");
    if let Some(note) = &gpu.note {
        println!("  {note}");
    }
}

fn gpu_row(device: &GpuDevice) -> Vec<Cell> {
    let vram = match (device.memory_used_bytes, device.memory_total_bytes) {
        (Some(used), Some(total)) => format!("{} / {}", bytes(used), bytes(total)),
        (None, Some(total)) => bytes(total),
        _ => "n/a".to_string(),
    };
    vec![
        Cell::new(&device.name),
        device
            .utilization_percent
            .map(usage_cell)
            .unwrap_or_else(|| Cell::new("n/a")),
        Cell::new(vram),
        Cell::new(
            device
                .temperature_celsius
                .map(|t| format!("{t:.0} °C"))
                .unwrap_or_else(|| "n/a".to_string()),
        ),
        Cell::new(device.driver.as_deref().unwrap_or("n/a")),
        Cell::new(&device.source),
    ]
}

fn section(title: &str) {
    println!();
    println!("{}", title.bold().cyan());
}

fn add_kv(table: &mut Table, key: &str, value: &str) {
    table.add_row(vec![Cell::new(key), Cell::new(value)]);
}

fn new_table() -> Table {
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    table.set_content_arrangement(ContentArrangement::Dynamic);
    if !style_enabled() {
        table.force_no_tty();
    }
    table
}

fn style_enabled() -> bool {
    std::env::var_os("NO_COLOR").is_none() && io::stdout().is_terminal()
}

fn usage_cell(pct: f32) -> Cell {
    let cell = Cell::new(percent(pct));
    if !style_enabled() {
        return cell;
    }
    let color = match pct {
        p if p >= 80.0 => Color::Red,
        p if p >= 50.0 => Color::Yellow,
        _ => Color::Green,
    };
    cell.fg(color)
}

fn usage_color(pct: f32) -> colored::Color {
    match pct {
        p if p >= 80.0 => colored::Color::Red,
        p if p >= 50.0 => colored::Color::Yellow,
        _ => colored::Color::Green,
    }
}
