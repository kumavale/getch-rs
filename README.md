# getch-rs

[![Actions Status](https://github.com/kumavale/getch-rs/workflows/CI/badge.svg)](https://github.com/kumavale/getch-rs/actions)
[![Crates.io](https://img.shields.io/crates/v/getch-rs.svg)](https://crates.io/crates/getch-rs)
[![Documentation](https://docs.rs/getch-rs/badge.svg)](https://docs.rs/getch-rs/)
[![License](https://img.shields.io/badge/license-MIT-blue.svg?style=flat)](LICENSE)

Read one key at a time from a Windows or Unix terminal without waiting for Enter.

## Usage

Add the crate to `Cargo.toml`.

```toml
[dependencies]
getch-rs = "0.3"
```

This program prints the first key you press. For example, Enter prints `Char('\r')`.

```rust
use getch_rs::Getch;

fn main() -> std::io::Result<()> {
    let reader = Getch::new();
    let key = reader.getch()?;
    println!("{key:?}");
    Ok(())
}
```

When reading several keys, create the reader once before the loop.
It may already hold the first byte of the next key.

### Terminal setup

`Getch::new()` accepts input from a terminal, file or pipe.
At the end of input, a zero-byte read returns `Key::Ctrl('z')`, just like
pressing Ctrl+Z. Only a NUL byte produces `Key::EOF`.

If your program depends on immediate input with echo off, use `Getch::try_new()`.
It reports setup errors so you can handle them before reading the first key.

The reader tries to restore the original settings on drop. Call `reader.restore()`
to handle errors during restoration.

## Examples

Run the interactive example and press q to exit.

```
$ cargo run --example getch
```

## Contributing

Issues and pull requests are welcome.

getch-rs uses the Rust 2024 edition and requires Rust 1.85 or later. In this repository, rustup uses the stable toolchain with rustfmt and Clippy.

To run the checks locally, install [cargo-deny](https://embarkstudios.github.io/cargo-deny/) and run the following commands.

```sh
cargo fmt --all -- --check
cargo rustdoc -- -D warnings
cargo build --all-targets
cargo test
cargo clippy --all-targets -- -D warnings
cargo deny check
```

When adding or changing a GitHub Action, run `gh actions-lock` and commit the updated lockfile with the workflow.
