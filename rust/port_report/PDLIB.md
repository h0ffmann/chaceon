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

(v) MetOcean `92e2cf66` and the ww3-gpu fork `c0eacbc4` are separate
references. Their grid and restart versions differ, and MetOcean can
reach 1,000 sweeps where the fork converges earlier. The strict comparison
of independently generated grids stops at the version header. Two
MetOcean `ww3_grid` runs with the same executable and inputs also differ
at byte 415144. The checker compares every byte.

With identical MetOcean inputs, the first divergence was Charnock
roughness at 34 wet boundary nodes in the initial frame.
MetOcean blanks dry points only in `w3iogomd.F90:3044-3098`. Preserving
the initial zero for wet boundary nodes made the first gridded frame
byte-identical.

The first numerical divergence in the restart spectrum was node 1,
bin 253, at 10 seconds. MetOcean wrote `0x305e1deb` and Rust wrote zero.
The pre-sweep owned spectra and halo copies agreed. The assembled
right-hand-side captures differed at 178 nodes that Rust skipped by
mesh status. MetOcean calls the source routine for each owned node
(`w3wavemd.F90:1483-1540`). CPU and CUDA source assembly now apply
the wet-point test for MetOcean and retain the ww3-gpu mesh-status
gate for the fork. MetOcean's residual computation also uses the
double-precision quotient before rounding the spectrum
(`w3profsmd_pdlib.F90:5900-6008`).

The MetOcean restart writer uses the wind arrays on the restart rank
(`w3iorsmd.F90:833-925`, `w3initmd.F90:575-584`). In this static ST0
case, inactive nodes outside the restart rank’s owned and halo nodes retain
their cold values on that rank. The Rust writer preserves that behavior.

(v) With MetOcean-generated inputs on both sides, strict `cmp` passed
for both restarts, gridded fields, point spectra, and the input grid in
the 60-step two-rank CPU replay and the one-step CUDA replays at two
and four ranks on one RTX 4090. One-step CPU replays at three and four ranks passed the same checks.
At four ranks a boundary Charnock value was overwritten by a halo at
node 84. The port follows the gather order in `pdlib_field_vec.F90:1309-1333`
for this diagnostic. These runs use the
existing reference grid and do not establish independent grid-writer parity.

For the same-input comparison, place the MetOcean `mod_def.ww3`,
`restart.ww3` and shell namelist in a fresh directory alongside each
run. Use the same rank count for the MetOcean and Rust forecasts. For
the first-step replay, set the stop time and final restart time in
both namelists to `20100801 000010`. Build and launch Rust as in the
MPI and CUDA commands below, then compare every file.

```bash
set -eu
for f in mod_def restart restart001 out_grd out_pnt; do
    cmp "$ref/$f.ww3" "$port/$f.ww3"
done
```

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
only halo columns move between host and device between sweeps. The CUDA runner uploads the spectrum before source assembly and returns
the restored action after the solve. The CUDA path assembles DB1 and TR1 contributions per node in Rust,
followed by spatial transport in triangle order and the diagonal
refraction contribution per spectral bin. The host still launches the kernels and gathers the result across ranks.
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

## Packed CUDA halo exchange

The Rust CUDA runner packs outgoing spectra in the same peer and node
order as the CPU exchange. One node can supply multiple peers. Each
incoming node has a single owner. The runner calls MPI_Alltoallv with
the original counts and unpacks received bins on the device before the
next sweep. It builds the index maps once per partition solve. Only the
halo crosses the host boundary between sweeps. The solver still transfers
the full solution at the end of a step.

(v) MetOcean 7.14 `92e2cf66`, LIMON, one step, two, three and four
MPI ranks sharing one RTX 4090. All five files matched at every rank
count. The grid and cold restart were shared inputs. The independent
grid comparison above remains open. No timing claim.

Use the CUDA build above. For each rank count prepare a fresh reference
directory beside the input directory with the MetOcean grid, cold restart
and shell namelist. Set the stop and final restart to `20100801 000010`.
Set `bin` to the MetOcean executable directory and `port` to an empty
sibling directory. Run under owner supervision.

```bash
set -eu
(cd "$ref" && mpirun -n "$n" "$bin/ww3_shel")
cp "$ref"/{ww3_shel.nml,mod_def.ww3,restart.ww3} "$port/"
mpirun -n "$n" rust/target/release/cuda_shel \
    rust/gpu-cuda/out/chaceon_sm89.cubin "$port"
for f in mod_def restart out_grd out_pnt restart001; do
    test -s "$port/$f.ww3"
    cmp "$ref/$f.ww3" "$port/$f.ww3"
done
```

## Device assembly and action units

The source, transport and solve kernels share the same device allocations
for the sparse matrix, right-hand side and action spectrum. The runner
zeros the two assembly buffers on the device each step. The source kernel
reads the original spectrum. The Rust CUDA `pdlib_action` kernel then
computes `VA / CG * CLATS` before transport and restores
`MAX(0, CG / CLATS * AC)` after solving. The CPU path uses the same Rust
expressions in the same order. The serial solver already masks its
result. After MPI sweeps the conversion kernel uses the physical wet
and direction masks before restoring action.

(v) Inspect the conversion arithmetic after `just ptx-native` with
`sed -n '/^.visible .entry pdlib_action(/,/^}/p' rust/gpu-cuda/out/chaceon.ptx`.
Both divisions compile to `div.rn.f32`. The earlier replay results above
predate this change. Serial and multi-rank runtime parity with these device
buffers remains unverified ⚠. The spectrum still returns to the host
after each step for the distributed gather and output path.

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
