# Repository Guidelines

## Project Structure

`rr-rust` is a terminal dashboard for monitoring remote hosts over SSH.
Within `src/`, `main.rs` handles CLI options and startup, and `hosts.rs` resolves
host names. `ssh.rs` runs `sample.sh` remotely. `metrics.rs` parses samples,
`app.rs` tracks host state and history, and `ui.rs` renders the Ratatui dashboard.

Rust unit tests live alongside the code they exercise. Integration scripts,
fake SSH, and sample fixtures live in `tests/`. The project page is in
`docs/index.html`.

## Build and Run

Use stable Rust and install OpenSSH on your PATH. Before monitoring a new
host, run `ssh user@machine` to verify its host key and configure key-based
sign-in. The dashboard disables password prompts.

- `cargo run --locked -- user@machine` starts a local development build.
- `cargo build --locked --release` builds the optimized binary in `target/release/`.

## Coding Style

Follow Rust 2024 conventions and use four-space indentation. Use
`snake_case` for modules and functions and `UpperCamelCase` for types.
Run `cargo fmt` to format changes. CI checks formatting with `cargo fmt --check`
and treats warnings as errors with `cargo clippy --locked --all-targets -- -D warnings`.

## Testing

Run `cargo test --locked` for Rust unit tests. Name each `#[test]` after
the behavior it checks, such as `layout_keeps_vram_last`. When changing
sample output, update the parser and relevant files in `tests/fixtures/`
together. CI sets no minimum coverage percentage.

On macOS and Linux, run both integration checks after building the release binary.

- `sh tests/sampler.sh` checks the sampling script.
- `python3 tests/dashboard.py ./target/release/rr-rust` exercises the dashboard
  in a pseudo-terminal with fake SSH, including retries and terminal restoration.

## Commits and Pull Requests

Follow recent commit subjects with a lowercase prefix and an imperative
summary, such as `fix: preserve the full online count in narrow dashboard headers`.
Use `feat:` for features and `release:` for version bumps.

Describe the behavior change, link related issues when applicable, and list
the checks you ran. For layout changes, include terminal dimensions and
a screenshot showing the affected view.
