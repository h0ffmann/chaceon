<!-- SPDX-License-Identifier: MPL-2.0 -->
# W3FLD2

The GFS switch replaces LN1 with SEED and FLD2. WW3@c0eacbc4
`model/src/w3srcemd.F90:1970-1985,2278-2301,2521-2543` sets the
seed before the tail, computes the input peak frequency and calls
`w3fld2md.F90:65-590` above the wind and wave-height thresholds.
The Rust translation uses the source scratch after dissipation and
writes the resulting peak frequency to the restart.

(v) The following x86 Linux CPU runs matched the grid definition,
both restart files, point spectra and field output byte for byte.

```sh
CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_gfs" \
  bash scripts/ww3_gpu_pair.sh "$WW3" "$GFS_BIN" default_20 light_2500 default_2500 storm_6
```

Other grid geometries and timing remain unchecked ⚠.

(v) See the [structured switch replays](W3PRO3.md#structured-switch-replays-on-2026-12-22) for CPU and CUDA comparisons.
