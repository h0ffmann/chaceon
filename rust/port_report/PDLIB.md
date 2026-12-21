<!-- SPDX-License-Identifier: MPL-2.0 -->
# PDLIB implicit propagation

The Rust CPU path implements the single-rank, static-depth IMPTOTAL
configuration in ww3-gpu's `switch_lab_pdlib`. It reads the Gmsh grid,
builds the local sparse rows and assembles the DB1 and TR1 contributions
before transport and refraction. It updates complete spectral blocks in
node order. The off-diagonal product rounds to single precision before
the double precision subtraction. Convergence uses the signed sum of
changes over each block and the configured percentage of unconverged
nodes. No current or water-level input is present in this case, so WW3
does not enter the frequency-shift branch.

## Evidence

(v) WW3@c0eacbc4, x86-64 Linux, one CPU rank, `ww3_tp2.6` (LIMON).
All 60 post-solve spectra matched byte for byte, 1,066,800 single
precision values per step. Changing the first byte in a copy of the
capture failed at the first node and spectral bin. Both restarts,
`out_grd.ww3` and `out_pnt.ww3` matched using independently generated
grids. The same files matched with DTMAX reduced from 10 to 5 seconds
and the run shortened to one minute.

**The full strict comparison fails** on `mod_def.ww3` at byte 415144.
The differences are confined to SI and CCON. Two independent WW3 runs
also differed there. See [the grid report](WW3_GRID.md#pdlib-regional-mesh-at-ww3c0eacbc4).
The solver recomputes local areas and connectivity from the mesh.

Build the reference with the PDLIB switch and debug symbols. Set
`WW3` to the pinned fork, `bin` to the absolute reference binary directory
and `WW3_GPU` to the ww3-gpu checkout. Run at the repository root.

```bash
cargo build --release --manifest-path rust/Cargo.toml \
  -p ww3_grid -p ww3_strt -p ww3_shel -p pdlib_cmp
export CHACEON_SWITCH="$WW3_GPU/switches/switch_lab_pdlib"
bash scripts/ww3_gpu_pair.sh "$WW3" "$bin" tp2.6_pdlib
```

The pair command prints its run directory before checking the files.
Set `root` to that directory. Keep the strict grid verdict above.
For independent solver checks use the following commands.

```bash
set -eu
case_dir="$root/tp2.6_pdlib"
for f in restart restart001 out_grd out_pnt; do
    cmp "$case_dir/ref/$f.ww3" "$case_dir/rust/$f.ww3"
done
capture=$PWD/regtests/capture/pdlib.gdb
mkdir "$case_dir/capture"
cp "$case_dir/ref/"{ww3_shel.nml,mod_def.ww3,restart.ww3} "$case_dir/capture/"
(cd "$case_dir/capture" && OMP_NUM_THREADS=1 gdb -batch -q -x "$capture" "$bin/ww3_shel")
rust/target/release/pdlib_cmp "$case_dir/rust" "$case_dir/capture/pdlib.va"
```

For the shorter run change `TIMESTEPS%DTMAX` to `5.` in both grid
namelists and change the stop and final restart times to
`20100801 000100` in both shell namelists. Regenerate each grid,
cold restart and forecast before repeating the comparisons.

## Scope

- The local geometry follows `PDLIB/yowpdlibmain.F90:1356-1417`.
  Its single precision coordinates differ from the grid writer's doubles.
- Source assembly follows `w3srcemd.F90:1600-1662` with LSLOC true.
  ST0's mean parameters use the same arithmetic as W3SPR1.
- The PDLIB gather in `pdlib_field_vec.F90:1353-1374,1796-1817`
  omits QKK. CFLTHMAX retains its initial value on this implicit path.
- Multi-rank halo exchanges, time-varying depth, currents, external
  boundary forcing, hot starts, other solver modes and device execution
  remain outside this evidence. No timing claim.
