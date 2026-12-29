#!/bin/bash
# Compile sam-mix.exe depuis Linux (Rust 1.91 + mingw-w64).
set -e
cd "$(dirname "$0")"
export PATH=/usr/lib/rust-1.91/bin:$PATH RUSTC_BOOTSTRAP=1
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo build -Zbuild-std=std,panic_unwind --release --target x86_64-pc-windows-gnu "$@"
