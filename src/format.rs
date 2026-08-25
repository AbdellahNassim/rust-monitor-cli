pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn bytes_per_sec(n: f64) -> String {
    format!("{}/s", bytes(n.max(0.0).round() as u64))
}

pub fn percent(p: f32) -> String {
    format!("{p:.1}%")
}

pub fn percent_of(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f64 / total as f64 * 100.0) as f32
    }
}

pub fn duration_secs(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m {s}s")
    } else if mins > 0 {
        format!("{mins}m {s}s")
    } else {
        format!("{s}s")
    }
}

pub fn usage_bar(pct: f32, width: usize) -> String {
    let pct = pct.clamp(0.0, 100.0);
    let filled = ((pct / 100.0) * width as f32).round() as usize;
    let filled = filled.min(width);
    format!("[{}{}]", "█".repeat(filled), "░".repeat(width - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_formats_units() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1024), "1.0 KiB");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(1024 * 1024), "1.0 MiB");
        assert_eq!(bytes(5 * 1024 * 1024 * 1024), "5.0 GiB");
    }

    #[test]
    fn percent_of_handles_zero_total() {
        assert_eq!(percent_of(10, 0), 0.0);
        assert!((percent_of(50, 100) - 50.0).abs() < f32::EPSILON);
    }

    #[test]
    fn percent_one_decimal() {
        assert_eq!(percent(12.34), "12.3%");
        assert_eq!(percent(100.0), "100.0%");
    }

    #[test]
    fn duration_formats_parts() {
        assert_eq!(duration_secs(7), "7s");
        assert_eq!(duration_secs(65), "1m 5s");
        assert_eq!(duration_secs(3661), "1h 1m 1s");
        assert_eq!(duration_secs(90_000), "1d 1h 0m");
    }

    #[test]
    fn usage_bar_clamps_and_fills() {
        assert_eq!(usage_bar(0.0, 4), "[░░░░]");
        assert_eq!(usage_bar(100.0, 4), "[████]");
        assert_eq!(usage_bar(150.0, 4), "[████]");
        assert_eq!(usage_bar(50.0, 4), "[██░░]");
    }

    #[test]
    fn bytes_per_sec_suffix() {
        assert_eq!(bytes_per_sec(1024.0), "1.0 KiB/s");
    }
}
