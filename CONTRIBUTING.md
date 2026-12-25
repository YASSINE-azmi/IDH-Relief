# Contributing

## The code format

The codes come from the [`idh-smc`](https://crates.io/crates/idh-smc) crate ([repository](https://github.com/YASSINE-azmi/IDH-SMC)). To try a local change to it, add `--config 'patch.crates-io.idh-smc.path="../IDH-SMC"'` to a cargo command.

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
