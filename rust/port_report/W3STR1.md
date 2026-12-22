<!-- SPDX-License-Identifier: MPL-2.0 -->
# W3STR1

The Rust kernel translates the lumped triad calculation in WW3@c0eacbc4
`model/src/w3str1md.F90:183-543`. The direct source step includes both the
combined increment and the separate increment after breaking
(`w3srcemd.F90:1490-1492,1508-1510,1782-1787`).

(v) On x86 Linux, the grid, initial restart, final restart, field and point
outputs matched byte for byte at both depths. At 6 m the TR1 reference
point output differed from the TR0 reference. Omitting the second increment
changed all three evolving outputs at 6 m.

```sh
CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_mpi_tr1" \
  bash scripts/ww3_gpu_pair.sh "$WW3" "$TR1_BIN" default_6 default_20
```

Timing and other grids remain unchecked ⚠.

(v) See the [structured switch replays](W3PRO3.md#structured-switch-replays-on-2026-12-22) for CPU and CUDA comparisons.
