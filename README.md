# cli-monitor

Cross-platform CLI that prints on-demand snapshots of CPU, memory, disks, network, processes, OS info, temperatures, and GPU stats.

Human-readable tables are the default. Pass `--json` for scripting.

## Build and run

Requires [Rust](https://rustup.rs/) (stable).

```bash
cargo run
cargo run --release
```

The binary is named `monitor`. After a release build:

```bash
./target/release/monitor
```

On Windows: `.\target\release\monitor.exe`

## Usage

```text
monitor [OPTIONS] [COMMAND]
```

Commands (omit for a full snapshot):

| Command      | What it shows                                      |
| ------------ | -------------------------------------------------- |
| `cpu`        | Global and per-core usage, brand, frequency        |
| `memory`     | RAM and swap                                       |
| `disk`       | Mounted volumes                                    |
| `network`    | Per-interface totals and rates                     |
| `processes`  | Top processes by CPU or memory                     |
| `info`       | OS, kernel, hostname, uptime, load average         |
| `temps`      | Hardware sensors (best-effort)                     |
| `gpu`        | GPU utilization / identity (best-effort)           |
| `all`        | Everything (same as no command)                    |

Options:

| Flag                 | Meaning                                      |
| -------------------- | -------------------------------------------- |
| `--json`             | JSON output (pretty); NDJSON with `--watch`  |
| `--watch`            | Reprint until Ctrl+C                         |
| `--interval <secs>`  | Watch interval (default: `2`)                |
| `--top <n>`          | Process list size (default: `10`)            |
| `--sort <cpu\|memory>` | Process sort key (default: `cpu`)          |

Examples:

```bash
monitor
monitor cpu --json
monitor processes --top 20 --sort memory
monitor --watch --interval 1
```

Set `NO_COLOR=1` to disable ANSI colors.

## Platform notes

- **CPU and network rates** need two samples. A one-shot command waits about 200ms internally so the first print is meaningful. `--watch` reuses the previous sample.
- **Load average** is Unix-only. On Windows it prints `n/a`.
- **Temperatures** come from OS sensors. Windows often reports nothing unless extra drivers expose them; the CLI says so instead of printing an empty table.
- **GPU**
  - NVIDIA: utilization, VRAM, and temperature via NVML when the driver is present (runtime-loaded; no NVIDIA SDK required to build).
  - Other GPUs: identity only — Windows WMI (`Win32_VideoController`) or Linux `/sys/class/drm`. Utilization for AMD/Intel/Metal is not in v1.
  - Missing GPU data never fails the rest of the snapshot.

## License

MIT
