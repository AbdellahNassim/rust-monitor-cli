use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct GpuSnapshot {
    pub devices: Vec<GpuDevice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuDevice {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utilization_percent: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_celsius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    pub source: String,
}

pub fn collect_gpus() -> GpuSnapshot {
    if let Some(snapshot) = collect_nvml() {
        if !snapshot.devices.is_empty() {
            return snapshot;
        }
    }

    let fallback = collect_fallback();
    if fallback.devices.is_empty() {
        GpuSnapshot {
            devices: Vec::new(),
            note: Some(
                "GPU stats are unavailable (no NVIDIA NVML driver and no OS fallback data)."
                    .to_string(),
            ),
        }
    } else {
        let has_util = fallback
            .devices
            .iter()
            .any(|d| d.utilization_percent.is_some());
        GpuSnapshot {
            devices: fallback.devices,
            note: if has_util {
                None
            } else {
                Some(
                    "Utilization is only available for NVIDIA GPUs via NVML; showing identity only."
                        .to_string(),
                )
            },
        }
    }
}

fn collect_nvml() -> Option<GpuSnapshot> {
    let nvml = nvml_wrapper::Nvml::init().ok()?;
    let count = nvml.device_count().ok()?;
    if count == 0 {
        return None;
    }

    let driver = nvml.sys_driver_version().ok();
    let mut devices = Vec::with_capacity(count as usize);

    for index in 0..count {
        let Ok(device) = nvml.device_by_index(index) else {
            continue;
        };
        let name = device
            .name()
            .unwrap_or_else(|_| format!("NVIDIA GPU {index}"));
        let utilization_percent = device.utilization_rates().ok().map(|u| u.gpu as f32);
        let (memory_used_bytes, memory_total_bytes) = match device.memory_info() {
            Ok(info) => (Some(info.used), Some(info.total)),
            Err(_) => (None, None),
        };
        let temperature_celsius = device
            .temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu)
            .ok()
            .map(|t| t as f32);

        devices.push(GpuDevice {
            name,
            vendor: Some("NVIDIA".to_string()),
            utilization_percent,
            memory_used_bytes,
            memory_total_bytes,
            temperature_celsius,
            driver: driver.clone(),
            source: "nvml".to_string(),
        });
    }

    if devices.is_empty() {
        None
    } else {
        Some(GpuSnapshot {
            devices,
            note: None,
        })
    }
}

fn collect_fallback() -> GpuSnapshot {
    #[cfg(windows)]
    {
        windows_wmi_gpus()
    }
    #[cfg(target_os = "linux")]
    {
        linux_sysfs_gpus()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        GpuSnapshot {
            devices: Vec::new(),
            note: Some(
                "GPU utilization is not available on this platform without NVIDIA NVML.".to_string(),
            ),
        }
    }
}

#[cfg(windows)]
fn windows_wmi_gpus() -> GpuSnapshot {
    match windows_wmi_gpus_inner() {
        Ok(devices) => GpuSnapshot {
            devices,
            note: None,
        },
        Err(_) => GpuSnapshot {
            devices: Vec::new(),
            note: Some("WMI GPU query failed.".to_string()),
        },
    }
}

#[cfg(windows)]
fn windows_wmi_gpus_inner() -> Result<Vec<GpuDevice>, Box<dyn std::error::Error>> {
    use serde::Deserialize;
    use wmi::{COMLibrary, WMIConnection};

    #[derive(Deserialize, Debug)]
    #[allow(non_snake_case)]
    struct VideoController {
        Name: Option<String>,
        AdapterRAM: Option<i64>,
        DriverVersion: Option<String>,
    }

    let com = COMLibrary::new()?;
    let wmi = WMIConnection::new(com)?;
    let results: Vec<VideoController> =
        wmi.raw_query("SELECT Name, AdapterRAM, DriverVersion FROM Win32_VideoController")?;

    let devices = results
        .into_iter()
        .filter_map(|row| {
            let name = row.Name.filter(|n| !n.trim().is_empty())?;
            if name.contains("Basic Render") {
                return None;
            }
            Some(GpuDevice {
                name,
                vendor: None,
                utilization_percent: None,
                memory_used_bytes: None,
                memory_total_bytes: row.AdapterRAM.filter(|v| *v > 0).map(|v| v as u64),
                temperature_celsius: None,
                driver: row.DriverVersion,
                source: "wmi".to_string(),
            })
        })
        .collect();

    Ok(devices)
}

#[cfg(target_os = "linux")]
fn linux_sysfs_gpus() -> GpuSnapshot {
    use std::fs;

    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return GpuSnapshot {
            devices: Vec::new(),
            note: Some("Could not read /sys/class/drm.".to_string()),
        };
    };

    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if !is_drm_card(&name) {
            continue;
        }

        let device_dir = entry.path().join("device");
        if !device_dir.exists() {
            continue;
        }

        let vendor_id = read_trimmed(device_dir.join("vendor"));
        let device_id = read_trimmed(device_dir.join("device"));
        let vendor = vendor_id.as_deref().and_then(vendor_name);

        let mut display_name = vendor
            .map(|v| format!("{v} GPU"))
            .unwrap_or_else(|| "GPU".to_string());
        if let (Some(vid), Some(did)) = (&vendor_id, &device_id) {
            display_name = format!("{display_name} ({vid}:{did})");
        }
        if let Some(label) = read_trimmed(device_dir.join("label")) {
            if !label.is_empty() {
                display_name = label;
            }
        }

        let vram = read_trimmed(device_dir.join("mem_info_vram_total"))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|v| *v > 0);

        devices.push(GpuDevice {
            name: display_name,
            vendor: vendor.map(str::to_string),
            utilization_percent: None,
            memory_used_bytes: None,
            memory_total_bytes: vram,
            temperature_celsius: None,
            driver: read_trimmed(device_dir.join("uevent")).and_then(|uevent| {
                uevent.lines().find_map(|line| {
                    line.strip_prefix("DRIVER=")
                        .map(|d| d.trim().to_string())
                })
            }),
            source: "sysfs".to_string(),
        });
    }

    GpuSnapshot {
        devices,
        note: None,
    }
}

#[cfg(target_os = "linux")]
fn is_drm_card(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("card") else {
        return false;
    };
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
}

#[cfg(target_os = "linux")]
fn read_trimmed(path: std::path::PathBuf) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
fn vendor_name(id: &str) -> Option<&'static str> {
    match id.to_ascii_lowercase().as_str() {
        "0x10de" => Some("NVIDIA"),
        "0x1002" => Some("AMD"),
        "0x8086" => Some("Intel"),
        _ => None,
    }
}
