#!/usr/bin/env bash
# Build on an x86-64 CUDA host with the toolchain in rust/gpu-cuda/rust-toolchain.toml.
# The device library must see the same libmvec data as the host build.
set -euo pipefail
cd "$(dirname "$0")/../rust/gpu-cuda"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CUDA_PATH="${CUDA_PATH:-/usr/local/cuda}"
export PATH="$CUDA_PATH/bin:$PATH"
export LD_LIBRARY_PATH="$CUDA_PATH/nvvm/lib64:$CUDA_PATH/lib64${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export USE_PREBUILT_LLVM=1
mkdir -p out
cargo run --locked --release -p chaceon-cuda-builder
for sm in 89 90; do
    ptxas --fmad=false -arch "sm_$sm" -m64 -o "out/chaceon_sm$sm.cubin" out/chaceon.ptx
done
