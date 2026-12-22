<!-- SPDX-License-Identifier: MPL-2.0 -->
# W3SIC4

Method 1 in WW3@c0eacbc4 `model/src/w3sic4md.F90:541-544,752-762`
computes the exponential fit and applies the low frequency override.
The Rust direct step evaluates the diagonal once per frequency and
applies the attenuation in `w3srcemd.F90:2175-2212`.
Other methods remain unsupported.

(v) The open-water and 30% concentration cases matched both restart
files, grid definition, field output and point output on x86 Linux.

```sh
CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_mpi_ic4" \
  bash scripts/ww3_gpu_pair.sh "$WW3" "$IC4_BIN" default_20 iceweak_20 ice1dated_20
```

Other attenuation laws and timing remain unchecked ⚠.

(v) See the [structured switch replays](W3PRO3.md#structured-switch-replays-on-2026-12-22) for CPU and CUDA comparisons.
