<!-- SPDX-License-Identifier: MPL-2.0 -->
# W3UIC1

The shell follows WW3@c0eacbc4 `model/src/w3wavemd.F90:1366-1386`
and `w3updtmd.F90:1638-1648` for the thickness update. It records the
forcing timestamp in the restart and interpolates thickness at point output.

(v) On x86 Linux both ice switches matched both restarts, grid definition,
point and field output. Without this update the final restart timestamp
and the thickness in the point output differed.

```sh
CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_mpi_ic1_is1" \
  bash scripts/ww3_gpu_pair.sh "$WW3" "$IC1_BIN" iceweak_20 ice1dated_20
```

See also [W3SIC4](W3SIC4.md). Device execution and timing remain unchecked ⚠.
