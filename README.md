# isokit

Read-only, sans-I/O reader for ISO 9660 / ECMA-119 volumes: volume descriptors, directories, Joliet, Rock Ridge and El Torito

Status: scaffold. Nothing here is implemented beyond `name()`.

## Use

    cargo add isokit    # after the first publish; the name is not yet reserved
    cargo run

## Develop

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo doc --no-deps

Minimum supported Rust version: 1.85 (see `docs/msrv.md`). Contributing: `CONTRIBUTING.md`.
