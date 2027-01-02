# rr-rust

An interactive SSH dashboard for CPU, RAM and GPU usage. It runs independently of
[rr](https://github.com/rileyhilliard/rr). No task runner, lock files, remote
installation or metrics database.

[Monitoring Macs and Linux machines over SSH](https://thunderheadxpler.blogspot.com/2026/12/monitoring-cpu-and-gpu-usage-on-macs.html) walks through the host setup and the graphs.

## Start

Install a current stable Rust toolchain and the OpenSSH client. From this directory:

```sh
cargo install --locked --path .
rr-rust user@machine
rr-rust workstation gpu1
rr-rust
```

The default Cargo install location is in your Cargo home under bin. On macOS
and Linux you can instead use `cargo install --locked --path . --root ~/.local`.
A prebuilt binary only needs OpenSSH on PATH. On Unix make downloaded binaries
executable with `chmod +x`.

Run interactive `ssh user@machine` first to verify the host key and set up
noninteractive sign-in with a key or SSH agent. Use SSH config aliases for
custom ports, identity files and jump hosts. The monitor makes a separate
noninteractive connection per host and disables forwarding. Password prompts
and automatic trust of new hosts are disabled.

## Hosts

No arguments loads every entry in the following optional UTF-8 file.

| Dashboard OS | File |
| --- | --- |
| macOS | `~/.config/rr-rust/hosts` |
| Linux and WSL2 | `$XDG_CONFIG_HOME/rr-rust/hosts` or `~/.config/rr-rust/hosts` |
| Windows (experimental) | `%APPDATA%\rr-rust\hosts` |

Use one SSH alias or a display name followed by a destination. Both LF and
CRLF work. Names must be unique. Arguments select display names or direct
destinations in the requested order.

```text
# Lab
workstation
gpu1 user@gpu.example.org
```

## Update interval

The default interval is 2 seconds. Use `rr-rust --interval 5s` for a five-second
interval. You can also use `--interval 5` or `--interval=5s`. Specify 1 to 65535
whole seconds. The dashboard header shows the selected interval.

```sh
rr-rust --interval 5s --graph-height 4 workstation gpu1
```

## Graph layout

By default, each CPU, RAM and GPU graph appears above its usage line.
Compact cards put the graph to the left of the usage value. VRAM usage
appears last when the GPU supplies memory readings.

Use `rr-rust --layout usage-first` to put usage before each graph.
Use `--layout graph-first` to select the default explicitly.
Both layouts work in the overview and expanded view.

## Graph height

Run `rr-rust --graph-height 4` to give each Braille or ASCII graph four
terminal rows. Add host names after the number to select specific hosts.
Choose 1 to 255 rows. Cards reduce the height when space is limited.
The expanded view keeps the requested height and scrolls.

Graphs default to six rows in both views.

## Controls

| Key | Action |
| --- | --- |
| Arrows, hjkl, mouse wheel | Move selection or scroll details |
| Home, End, Page Up, Page Down | Jump through the list or details |
| Enter, Esc | Expand, return |
| s | Cycle online first, name, CPU, RAM and GPU |
| r | Retry offline hosts now without interrupting healthy connections |
| a | Switch between Braille and ASCII graphs |
| ? | Toggle help |
| q, Ctrl+C | Quit |

The dashboard keeps up to 600 samples per host in memory. Each graph shows
the latest two samples per column. Yellow starts at 70% and red at 90%.
The GPU summary shows the busiest device. Expand to see all GPUs and Linux
CPU cores. CPU needs two Linux samples. Missing measurements appear as N/A
or are omitted. Unified memory systems may have no dedicated VRAM reading.

## Compatibility

- Dashboard builds target macOS and Linux on ARM64 and x86-64. Native Windows
  ARM64 and x86-64 are experimental. Use Windows Terminal with OpenSSH Client.
  WSL2 uses the Linux build and its own SSH configuration.
- Remote Linux hosts need a POSIX shell and /proc. NVIDIA usage comes from
  nvidia-smi. A Jetson sysfs load counter is tried when nvidia-smi returns no usable utilization.
  The Jetson counter appears separately so NVIDIA names and memory readings remain available.
  Jetson support is hardware dependent and unverified.
- Remote macOS hosts use top, vm_stat, sysctl and optional Apple GPU data
  from ioreg. One invocation of top takes two readings per cycle. The second
  reports CPU usage over the selected interval. Native Windows remote sampling is unsupported.
- One persistent SSH connection per host runs a fixed read-only shell loop.
  Collection overhead can extend the interval. SSH allows 5 seconds to connect.
  The sampler has 8 seconds to announce startup. Linux then has 8 seconds
  to send its first sample. macOS and subsequent Linux samples have the
  selected interval plus 8 seconds.
  A disconnect clears stale values and retries after 5, 10, 20, 40, then 60 seconds until sampling resumes.
  For offline hosts, test `ssh -oBatchMode=yes HOST uname -s` directly.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
# macOS and Linux
sh tests/sampler.sh
python3 tests/dashboard.py ./target/release/rr-rust
```

The dashboard test runs the release binary in a pseudo-terminal with fake SSH.
It checks offline diagnostics, manual retry, help, quit and terminal restoration.

CI builds each platform separately. For release testing, start with a mix of
online and offline hosts, inspect the expanded view, resize the terminal,
reconnect, and quit. Verify the terminal is restored and SSH children exit.
Native Windows still needs this interactive check.

Adapted from the MIT-licensed rr monitor. See LICENSE for attribution.
