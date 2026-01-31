# Development Guide

## Repository layout

```text
assets/            App icons and UI assets
config/            Default configuration template
scripts/           Build and packaging helpers
src/               Application source
tests/             Integration tests
```

## Tooling

- Rust 1.70+ (edition 2021)
- `cargo` for builds and tests
- `rustfmt` and `clippy` for formatting and linting

## Build

```bash
cargo build
cargo build --release
```

## Run

DevCam is primarily a GUI/tray app. Run from your build output:

```bash
# Debug
cargo run

# Release
./target/release/devcam
```

## Tests

```bash
cargo test
```

## Lint and format

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
```

## Logging

Logging uses `tracing`. Control verbosity via `RUST_LOG`:

```bash
RUST_LOG=devcam=debug cargo run
```

Logs are emitted to stdout/stderr by default.

## Continuous integration

GitHub Actions runs:

- `cargo fmt` (check)
- `cargo clippy` (deny warnings)
- Unit and integration tests on Windows + Linux
- Release builds on push to `main`

See `.github/workflows/ci.yml` for details.
