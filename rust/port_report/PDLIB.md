<!-- SPDX-License-Identifier: MPL-2.0 -->
# PDLIB implicit propagation

The Rust solver implements the static-depth IMPTOTAL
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

## MetOcean 7.14 reference

(v) The PDLIB switch builds at the MetOcean pin `92e2cf66`. Its file
headers differ from fork `c0eacbc4`. The LIMON grid and restart start
with versions `2021-08-06` and `2021-05-28` on MetOcean, compared with
`2024-11-25` and `2024-04-26` on the fork. The MetOcean solver also
reaches its 1,000-sweep limit on steps where the fork converges earlier.
The fork results below do not establish MetOcean parity. On two CPU ranks
the strict pair stopped at byte 43 in the grid header. Direct comparisons
also differed for both restarts, gridded output and point output. A second
`ww3_grid` run from the same inputs and executable produced a different
`mod_def.ww3` starting at byte 415144. No files or bytes were excluded. A separate solver comparison used
MetOcean's exact grid and cold restart on both sides. The Rust reader
accepted the older records and the two-rank Rust solver finished. The
final restart and both output files still differed, so format differences
alone do not account for the failed parity check. Two two-rank MetOcean
forecasts with the same grid and restart produced identical final restart,
gridded fields and point spectra. MetOcean computes the convergence sum
from the double-precision quotient (`model/src/w3profsmd_pdlib.F90:5900-6008`
at `92e2cf66`). The Rust MetOcean solve keeps that quotient for the
convergence check and rounds it for the spectrum update. The gridded
fields still diverge with this change.

(v) The initial gridded record first differed in Charnock roughness at
34 wet boundary nodes. MetOcean blanks dry points only in
`model/src/w3iogomd.F90:3044-3098`. Preserving the initial zero for wet
boundary nodes makes the complete initial gridded frame byte-identical.
A separate two-rank forecast stopped at 10 seconds still differs in
significant wave height and in the restart spectrum. The first spectral
difference is node 1, bin 253, with MetOcean writing `0x305e1deb` and
Rust writing zero. The captured MetOcean halo spectra agreed with their
owners before the first sweep.

To reproduce, set `WW3` to the MetOcean checkout at the stated pin and
`bin` to its PDLIB build. Use the MPI pair command below with two ranks.
Run `ww3_grid` again in a sibling directory with the same grid namelist
and shared inputs, then compare the two model definitions with `cmp`.

## MPI and CUDA

(v) On 2026-12-21 the 60-step LIMON case at WW3@c0eacbc4 gave identical
cold and final restarts, gridded fields and point spectra in these runs.
Each comparison used the same rank count on both sides. The strict grid
failure above applies to every row.

| Rust solver | MPI ranks | Device |
|---|---|---|
| CPU | 1, 2, 3, 4 | x86-64 Linux |
| Rust-CUDA | 1, 2 | One RTX 4090, shared by both ranks in the two-rank run |

The one-rank and two-rank WW3 final restarts differ. Two independent
two-rank WW3 forecasts agreed. The unweighted graph follows triangle
order in `PDLIB/yowpdlibmain.F90:305-412,498-717`. Each rank calls the
same system ParMETIS partitioner as WW3, with seed 15 and one-based
indices. The Rust solver updates owned nodes in global order, exchanges
neighbor spectra after each sweep and sums integer convergence counts
across ranks. Only rank zero writes output. Every rank retains a copy
of the mesh.

One CUDA block processes a partition. Threads solve spectral bins in
parallel. One lane accumulates signed changes in WW3 order. With MPI,
only halo columns move between host and device between sweeps. Each
step transfers the assembled system and spectrum to the GPU and returns
the solution for host processing. The CUDA path assembles DB1 and TR1 contributions per node in Rust,
followed by spatial transport in triangle order and the diagonal
refraction contribution per spectral bin. The host still orchestrates
the kernels, converts action units and transfers intermediate matrices.
(v) The CPU replay after sharing the source routine still matched all 60
captured spectra. The supervised two-rank RTX 4090 run with source, transport and
refraction assembly on CUDA matched both restarts and both model
outputs against the fork on the 12-step and 60-step LIMON cases.
The strict grid mismatch persisted.
Fully resident propagation and separate physical GPUs remain
unverified. The ledger keeps these paths at `translated`.

Use the system MPI and 32-bit ParMETIS build in [VERSIONS.md](../../VERSIONS.md).
Set the variables from the reference instructions above. Build the CUDA
binary with the matching toolkit. Run the hardware commands under owner
supervision. For each rank count use a fresh pair directory. The pair
command stops at the grid difference after both forecasts finish.

```bash
cargo build --manifest-path rust/Cargo.toml --release -p ww3_shel --features pdlib-mpi
cargo build --manifest-path rust/Cargo.toml --release -p spirv_shel --bin cuda_shel --features cuda,pdlib-mpi
just ptx-native
export CHACEON_RANKS=2   # repeat with 1, 3 and 4 for CPU
bash scripts/ww3_gpu_pair.sh "$WW3" "$bin" tp2.6_pdlib
```

Set `case_dir` as above and run the four CPU comparisons. For one or
two ranks run the device solver in a new directory with the Rust inputs.

```bash
mkdir "$case_dir/cuda"
cp "$case_dir/rust/"{ww3_shel.nml,mod_def.ww3,restart.ww3} "$case_dir/cuda/"
mpirun -n "$CHACEON_RANKS" rust/target/release/cuda_shel \
    rust/gpu-cuda/out/chaceon_sm89.cubin "$case_dir/cuda"
for f in restart restart001 out_grd out_pnt; do
    cmp "$case_dir/ref/$f.ww3" "$case_dir/cuda/$f.ww3"
done
cmp "$case_dir/ref/mod_def.ww3" "$case_dir/cuda/mod_def.ww3"
```

## Scope

- The local geometry follows `PDLIB/yowpdlibmain.F90:1356-1417`.
  Its single precision coordinates differ from the grid writer's doubles.
- Source assembly follows `w3srcemd.F90:1600-1662` with LSLOC true.
  ST0's mean parameters use the same arithmetic as W3SPR1.
- The PDLIB gather in `pdlib_field_vec.F90:1353-1374,1796-1817`
  omits QKK. CFLTHMAX retains its initial value on this implicit path.
- Time-varying depth, currents, external boundary forcing, hot starts,
  other solver modes, weighted partitions and multi-GPU runs
  remain outside this evidence. No timing claim.
