#!/bin/bash -eu

# ClusterFuzzLite expects every fuzz target binary in $OUT.
cd "$SRC/pyngo"
cargo fuzz build -O
cp "fuzz/target/x86_64-unknown-linux-gnu/release/fuzz_compiler" "$OUT/"
