# W3ULEV, W3UICE: water levels and ice concentration in a run

`shel.rs` translates `W3ULEV` (`model/src/w3updtmd.F90:2012-2539` at `92e2cf66`) and `W3UICE` (`:1755-1998`) for `IC0`, with
the scalar inputs `W3FLDH` and `W3FLDG` give them. `grid.rs` has the ice part of `W3UTRN`. The host computes the ice mask, depths and dispersion tables.

**Status: `host`.** The CUDA runner applies ice transitions to resident spectra and refreshes the
propagation tables and source mask. For water levels, the device kernel in `ulev.rs` clears drying and rewetting columns
and redistributes action across frequency bins. Each direction visits sea points in order to carry
`RD2` as in ww3-gpu's `kokkos/src/ww_kokkos/updt_w3ulev.hpp:38-47` at `7a993e3`. Only the
old and new dispersion data and column actions accompany the update. The spectrum stays resident.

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


## Structured water level replay

(v) On 2026-12-22, the Rust CPU and RTX 4090 CUDA runners matched MetOcean `92e2cf66`
and the ww3-gpu Fortran reference `5123f40d` byte for byte. In each case the three files
were `out_grd.ww3`, `out_pnt.ww3` and `restart001.ww3`. Each reference supplied its own
grid and initial restart. Their file versions differ. The comparison covers the structured
shell, including the resident remap, with homogeneous levels and nested input.
File-driven water levels on CUDA and the new SPIR-V runtime path remain unverified ⚠.

Use the [boundary replay](W3IOBC.md#reproduce-the-structured-shell-comparison) with each
reference's own `ww3_tr1/input_bndin`, grid, cold restart and nest file. Build both Fortran
references with `switch_lab_shrd` and the same x86-64 toolchain. Before building the host
runner and device module, select the reference math tables with
`export CHACEON_LIBMVEC=$(ldd "$bin/ww3_shel" | awk '/libmvec.so.1 =>/ {print $3}')`.

In place of the restart-date edit in that procedure, use these commands for each fresh
directory, setting `case_name` to `level`, `shallow` or `dry`.

```bash
python3 scripts/bound_gen.py
sed -f work/bound_in/level.sed "$root/input_bndin/ww3_shel.nml" >"$root/ref/ww3_shel.nml"
case "$case_name" in
    shallow) sed -i 's/-60\./-196./;s/-80\./-180./' "$root/ref/ww3_shel.nml" ;;
    dry) sed -i 's/-60\./-10000./;s/-80\./0./' "$root/ref/ww3_shel.nml" ;;
esac
```

The original MetOcean CPU and CUDA outputs agreed with each other but differed from the
reference at byte 10397 of `out_grd.ww3` in `level` (v, `cmp` in the procedure above).
Selecting the x86 math by grid file version excluded MetOcean from the pinned glibc path.
The build now uses the verified glibc tables for both formats. Scalar `tanhf`, `atan2f` and `log10f`
alone left a difference at byte 44346. Vector math alone left the first difference unchanged.
The vector calls can be inspected with
`objdump -dr "$build/model/src/CMakeFiles/ww3_lib.dir/w3src4md.F90.o" | grep _ZGV`.

## Wind and water levels from files

(v) The six-hour `ww3_tp2.15` replay with MetOcean `92e2cf66` matched on CPU and RTX 4090 CUDA
on 2026-12-22. The earlier runner first differed at byte 9602 of the initial
gridded fields, byte 206 of point output and byte 11523 of the final restart.
The initial field precedes the first level change. The x86-64 build calls
scalar `atan2f` for wind direction and four-lane `expf` and `cosf` for the
initial spectrum. Check the object with
`objdump -dr "$build/model/src/CMakeFiles/ww3_lib.dir/w3updtmd.F90.o" | grep -E '_ZGV|atan2f'`.
The Rust implementation now selects these routines for the same pinned
glibc build as the other source and dispersion functions.

Use the same switch and math tables as above. Set `src` to the reference checkout
and `bin` to its executable directory, both absolute. Run CUDA under owner supervision.

```bash
set -eu
export OMP_NUM_THREADS=1
python3 scripts/forcing_gen.py
root=$(mktemp -d "$PWD/work/file-level.XXXXXX")
cp -RL "$src/regtests/ww3_tp2.15/input" "$root/"
mkdir "$root"/{ref,cpu,cuda}
cp "$root/input/"{ww3_grid.nml,ww3_shel.nml,ww3_strt.inp} "$root/ref/"
sed -i "/DATE%RESTART/d; /^&OUTPUT_DATE_NML/a\ DATE%RESTART = '20140310 060000' '3600' '20140310 060000'" "$root/ref/ww3_shel.nml"
sed -i -f work/forcing/level.sed "$root/ref/ww3_shel.nml"
(cd "$root/ref" && "$bin/ww3_grid")
for p in wind lev; do
    cp "work/forcing/input/ww3_prep_$p.inp" "$root/ref/ww3_prep.inp"
    (cd "$root/ref" && "$bin/ww3_prep")
done
(cd "$root/ref" && "$bin/ww3_strt" && "$bin/ww3_shel")
for side in cpu cuda; do
    cp "$root/ref/"{mod_def.ww3,restart.ww3,ww3_shel.nml,wind.ww3,level.ww3} "$root/$side/"
done
rust/target/release/ww3_shel "$root/cpu"
rust/target/release/cuda_shel rust/gpu-cuda/out/chaceon_sm89.cubin "$root/cuda"
for side in cpu cuda; do
    for f in out_grd out_pnt restart001; do
        cmp "$root/ref/$f.ww3" "$root/$side/$f.ww3"
    done
done
```
