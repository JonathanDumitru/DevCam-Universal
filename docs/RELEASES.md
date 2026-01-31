# Release Process

## Versioning

- The project version is defined in `Cargo.toml`.
- Tags should follow the `vX.Y.Z` pattern to trigger release automation.

## CI workflow

The GitHub Actions workflow (`.github/workflows/ci.yml`) performs:

- Lint: `cargo fmt --check` and `cargo clippy` (deny warnings)
- Tests: unit + integration tests on Windows and Linux
- Build: release artifacts for Linux and Windows on pushes to `main`

## Release automation

When a tag starting with `v` is pushed, CI:

1. Downloads the Linux and Windows build artifacts.
2. Creates archives:
   - `devcam-linux-x86_64.tar.gz`
   - `devcam-windows-x86_64.zip`
3. Publishes a GitHub Release with generated notes.

## Manual packaging

You can also create packages locally using the scripts in `scripts/`.
