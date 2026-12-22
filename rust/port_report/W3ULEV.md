# W3ULEV, W3UICE: water levels and ice concentration in a run

`shel.rs` translates `W3ULEV` (`model/src/w3updtmd.F90:2012-2539` at `92e2cf66`) and `W3UICE` (`:1755-1998`) for `IC0`, with
the scalar inputs `W3FLDH` and `W3FLDG` give them. `grid.rs` has the ice part of `W3UTRN`. The host computes the ice and water level updates.

**Status: `host`.** The CUDA runner applies ice transitions to resident spectra and refreshes the
propagation tables and source mask. The device runner still rejects water level inputs.

## Result

`just forcing-all`: `out_grd.ww3`, `out_pnt.ww3` and the last restart are byte-identical on `forcing_gen.py`'s variants on
`ww3_tp2.15`'s grid: levels that dry and wet cells, small levels that remap spectra, input that starts late and ends early, ice
with `CICE0 < CICEN`, linear and exponential, both together, homogeneous input, a restart in mid-run, and `ww3_tic2.2` and
`ww3_ts3` (v). `just bound-all`'s `level` adds a homogeneous level with no other input to break up the last segment.

## Traps

- `FLLSTL` is set when the input ends, and `INFLAGS1(1)` goes false only after the next `W3WAVE` (`ww3_shel.F90:2565-2582`).
  That call still has `TLN` at `TN` plus a second, so `W3ULEV` fires at the midpoint and `TLEV` in the restart becomes
  `TN + 1`. Another input that splits the segment before the midpoint hides this, as file winds did in `forcing-all`'s
  `homog`; the first version turned the field off at once and passed that case.
- `FLLSTI` is set only in `W3FLDG`'s branch: homogeneous ice stays on with `TIN` at `TN` plus a second.
- A field at `T0` itself ends `W3FLDG`'s search for levels and ice, unlike interpolated fields.
- `W3DIMA` starts `CFLXYMAX`, `CHARN` and the fluxes at `UNDEF`, and a point `W3SRCE` has not reached is written so.

## What stops

- `RD2` in `W3ULEV` is read unset when no old wavenumber reaches the new first one. Rust keeps the value of the point
  before, which is not proved to be what that stack slot holds ⚠.
- Icebergs (`ISI`), `TRFLAG` 1 and 2, tides. The dated CUDA runs below cover only specific ice switches.

## Timing

None.

## Resident ice updates against ww3-gpu

(v) The structured IC0 CUDA replay on 2026-12-22 used an RTX 4090 and the
ww3-gpu fork at `c0eacbc4`. Both restarts, the grid, gridded fields and
point spectra matched byte for byte. The freeze transition clears the
affected spectrum columns on the device. The thaw transition also
clears its changed columns. Both transitions refresh the propagation
tables and source active mask. Source diagnostics at inactive points
retain the host values, including fields read by output after a freeze.

Start with the `default_20` inputs prepared by `scripts/ww3_gpu_pair.sh`
with `switch_lab_shrd`. Enable homogeneous ice concentration in both
shell namelists and append three ICE entries with values 0, 0.9 and 0
at `19680606 000000`, `001500` and `003000`. Set the stop and final
restart to `19680606 004500` and gridded output to 900 seconds. Run the
reference and CUDA shells in fresh directories `ref` and `port` with
their respective grid and cold restart. Under owner supervision run
the following from the Chaceon root.

```bash
set -eu
OMP_NUM_THREADS=1 rust/target/release/cuda_shel \
    rust/gpu-cuda/out/chaceon_sm89.cubin "$port"
for f in mod_def restart restart001 out_grd out_pnt; do
    cmp "$ref/$f.ww3" "$port/$f.ww3"
done
```

(v) Dated homogeneous ice cases built with the ww3-gpu IC1/IS1 and IC4
method 1 switch combinations also passed the same five comparisons
on an RTX 4090. Those runs used the 36-hour `ww3_ts1` forecasts from PR #27 with their original dated concentration
and ice parameter inputs.
