<!-- SPDX-License-Identifier: MPL-2.0 -->
# W3SREF

The structured shoreline path follows WW3@c0eacbc4
`model/src/w3gdatmd.F90:3394-3540` for coastal orientation,
`w3ref1md.F90:258-653` for directional redistribution and
`w3srcemd.F90:2310-2341` for the final increment.

(v) On x86 Linux the 1-D coastal case matched the grid, both restarts,
fields and point spectra. Running the same input with REF0 instead of
REF1 changed the point spectra. The open-water case also matched.

```sh
CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_mpi_ref1" \
  bash scripts/ww3_gpu_pair.sh "$WW3" "$REF1_BIN" tp1.7 default_20
```

Mapped slopes and rotated coastlines remain unsupported. Iceberg and subgrid
reflection and timing remain unchecked ⚠.

(v) See the [structured switch replays](W3PRO3.md#structured-switch-replays-on-2026-12-22) for CPU and CUDA comparisons.
