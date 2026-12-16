# Contributing

Contributions are welcome and will be fully credited.

## Pull Requests

- **Add tests** — your change should come with a test in `tests/` that pins its behavior. Use the process fake; no test may run a real rclone.
- **Keep the checks green** — `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` must pass.
- **Document behavior** — update `README.md` when your change affects how the package is used. Its Rust examples run as doctests.
- **One feature per PR** — smaller pull requests are reviewed and merged faster.

Keep `Cargo.lock` committed so CI and advisory checks are reproducible.

## Reporting Issues

Please use the issue templates and include the package, Rust, Laravel Rust and rclone versions plus the exact error output. For anything security-related, follow the [security policy](SECURITY.md) instead of opening a public issue.
