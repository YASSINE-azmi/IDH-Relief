# Contributing

## Layout

Until `idh-smc` 0.1 is on crates.io, the app depends on the crate by path: clone both repositories side by side.

```text
<dir>/IDH-SMC      https://github.com/YASSINE-azmi/IDH-SMC
<dir>/IDH-Relief   this repository
```

## Checks

Every change passes these before it is committed:

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

## Rules

- Rust 1.85 or newer, edition 2024; `#![forbid(unsafe_code)]`.
- Public items are documented: a one-line summary, `# Errors` on fallible functions, `# Panics` where a function can panic.
- No network use at runtime. The server binds `127.0.0.1` only.
- Nothing personal is written to disk in plaintext; tests use generated keys and passphrases only.
- Conventional commit messages, for example `feat(cards): household record`.

## License

By contributing, you agree that your contributions are dual-licensed under MIT OR Apache-2.0, as described in the [README](README.md#license).
