# Contributing to DevCam

Thanks for your interest in contributing!

## Quick start

1. Fork the repository and create a feature branch.
2. Make your changes with clear commit messages.
3. Run formatting, linting, and tests:

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

4. Open a pull request with a clear description of the change and any relevant context.

## Coding guidelines

- Keep changes focused and scoped to the smallest useful unit.
- Prefer small, composable modules over large functions.
- Avoid introducing new dependencies unless necessary.

## Documentation

If you change behavior or configuration, update the relevant docs under `docs/`.

## Reporting issues

- Use the issue tracker for bugs and feature requests.
- Include OS, version, and repro steps when possible.
