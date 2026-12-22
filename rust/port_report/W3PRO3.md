# W3PRO3 and W3UQCK: propagation

`rust/crates/ww3-kernels/src/pro3.rs` translates `W3XYP3`, `W3KTP3` and `W3QCK1`, `W3QCK2`, `W3QCK3` for the
`PR3 UQ` switches. `rust/crates/ww3-host/src/{grid,iors,shel}.rs` add the maps, the grid metrics, gradients,
the restart file, forcing, `W3GATH`, `W3SCAT`, `W3IOPP` and the time loop for many sea points.

**Status: `spirv`** (ADR-0005) on lavapipe, CPU Vulkan, and `host`. The later CUDA
boundary comparisons are recorded below and in [W3IOBC](W3IOBC.md).

## Result

The reference and Rust run the regtest's namelists under `switch_chaceon_shrd`, with one restart added at the
last time step, which holds every sea point's spectrum. `cmp` judges each file. CPU is `just tp-all`, SPIR-V
is `scripts/spirv_pair.sh`, which runs `W3XYP3`, `W3KTP3` and `W3SRCE` as compiled shaders inside the time loop,
all on one resident `VA`.

| Regtest | Sea points × `NSPEC` | Active | Bytes compared | CPU | SPIR-V |
|---|---|---|---|---|---|
| `ww3_tp1.1` | 360 × 12 | `FLCX`, closed | 276 908 | identical | identical |
| `ww3_tp1.2` | 121 × 12 | `FLCY`, spherical | 62 774 | identical | identical |
| `ww3_tp1.3` | 42 × 12 | `FLCX`, shoaling | 115 606 | identical | identical |
| `ww3_tp1.4` | 11 × 72 | `FLCX FLCTH` | 265 998 | identical | identical |
| `ww3_tp1.5` | 11 × 72 | `FLCY FLCTH` | 271 426 | identical | identical |
| `ww3_tp1.6` | | `FLCX FLCK`, `current.ww3` | 1 242 187 | identical | identical |
| `ww3_tp1.7` | 25 × 720 | `FLCX FLCY FLCTH FLSOU` | 8 336 692 | identical | identical |
| `ww3_tp1.8` | 49 × 2700 | `FLCX FLCTH FLSOU` | 856 318 | identical | identical |
| `ww3_tp1.9` | 270 × 6300 | `FLCX FLSOU` | 7 527 143 | identical | identical |
| `ww3_tp1.10` | 49 × 2880 | `FLCX FLSOU` | 4 652 073 | identical | identical |
| `ww3_tp2.1` | 973 × 72 | `FLCX FLCY`, land | 1 542 790 | identical | identical |
| `ww3_tp2.2` | 17381 × 216 | `FLCX FLCY FLCTH`, wind, current | 20 412 156 | identical | identical |
| `ww3_tp2.3` | 1656 × 360 | `FLCX FLCY`, averaging | 3 292 282 | identical | identical |
| `ww3_tp2.4` | 14548 × 360 | `FLCX FLCY FLCTH`, land | 23 057 514 | identical | identical |
| `ww3_tp2.4` `curv` | | curvilinear | 4 485 226 | identical | identical |
| `ww3_tp2.15` | | see below | 2 492 258 | identical | identical |
| `ww3_tp2.15` two legs | | full restart read | 4 404 550 | identical | second leg identical |

CPU: 50 files, 83 293 901 bytes, 0 differ. SPIR-V: 44 files, 78 889 351 bytes, 0 differ. All 18 `ww3_ts1`
variants pass `just ts1-pair` through this driver, on `out_grd.ww3` and `out_pnt.ww3`.

```bash
just tp-all
just spirv-pair ww3_tp2.4
```

### Two regtests are changed to run here

- **`ww3_tp2.15`:** its `wind.nc` is not in the regtest's input, so `scripts/tp215_wind.sed` gives it three
  homogeneous winds. Grid, obstructions, `ST4 NL1 BT1 DB1 LN1`, `W3UINI` and the field list are the regtest's.
- **`ww3_tp2.2`:** `scripts/tp22_no_track.sed` drops `DATE%TRACK`, since `W3IOTR` is not ported.

## Why to believe it

The first pass found real bugs, so a match here means something: `ww3_tp1.2` caught `CLATS` read one sea point
off, which `ww3_tp1.1` hides on the equator.

Every fault below changes bytes, and the rebuild without it gives 0 (restart bytes):

| Fault | Where | Case | Bytes |
|---|---|---|---|
| `QBN` cap 1 to 0.9999999 | CPU | `ww3_tp1.1`, `ww3_tp2.4` | 1 176, 2 762 320 |
| `QBN` cap 1 to 0.9999999 | **in the shader** | `ww3_tp1.1`, `ww3_tp2.3` | 1 176, 753 071 |
| `DQNZ` floor 1e-15 to 1e-14 | CPU | `ww3_tp1.2`, `ww3_tp2.4` | 130, 6 060 641 |
| 1e-7 in the `QB` blend | CPU | `ww3_tp1.1` | 1 288 |
| 1e-7 on the averaging weights | CPU | `ww3_tp2.3` | 510 839 |
| 1e-7 on `W3KTP3`'s depth refraction | CPU | `ww3_tp1.4`, `ww3_tp2.4` | 77, 14 164 |
| 1e-7 on `W3KTP3`'s depth refraction | **in the shader** | `ww3_tp1.4` | 77 |
| 1e-7 on `W3KTP3`'s great circle term | CPU | `ww3_tp2.4` | 1 070 959 |
| The `JN` choice of transparency | CPU | `ww3_tp2.15` | 906 019 |
| 1e-7 on `W3QCK2`'s CFL | CPU | `ww3_tp1.6` | 307 |
| 1e-7 on the current in `CXTOT` | CPU | `ww3_tp2.2`, `ww3_tp1.6` | 576 323, 300 |
| 1e-7 on `W3SRCE`'s `FF2` | **in the shader** | `ww3_ts1` storm 6 m | 1 374 799 of `out_pnt.ww3` |

These changed 0 bytes, and why:

- `QCN` clamp -0.1 to -0.1000001: a clamped `QCN` gets `CFAC=1`, which discards it.
- `CFL` floor 1e-10 to 1e-9: no flux has `|CFL|` that small.
- `CXC` × 1.5 on `ww3_tp2.2`: the group velocity sets `CGN`, so `NTLOC` does not move.
- 1e-7 on `W3KTP3`'s current term on `ww3_tp2.2`: a homogeneous current has no gradient. **Current refraction
  has no fault run that reaches it ⚠.**
- `W3QCK2` on `ww3_tp2.2`: that grid does not set `FLCK`.

## What SPIR-V needs

`scripts/spirv.sh` builds with rust-gpu's own `spirv-opt` pass off, decorates every float operation
`NoContraction` and widens `f32` division with `rust/tools/spirv_exact`, then runs `spirv-opt -O` and
`spirv-val`. The order is the point: `spirv-opt` folds floats on an undecorated module.

Restart bytes differing, compiled each way:

| Module | `ww3_tp1.1` | `ww3_tp1.4` | `ww3_tp2.3` | `ww3_tp2.15` |
|---|---|---|---|---|
| Decorated after rust-gpu's `spirv-opt`, plain `/` | 1 124 | 103 | 773 478 | 341 225 |
| Undecorated, `f64` division in the kernel | 1 173 | 102 | 755 547 | 311 982 |
| Decorated after it, `f64` division in the kernel | 0 | 0 | 0 | 0 |
| Decorated before `spirv-opt`, the pipeline now | 0 | 0 | 0 | 0 |

So the third row was a workaround for the order, and the kernel divides as the Fortran does again. Why a
device might still differ, and all source-term numbers: `docs/log/2026-10-31-spirv-bit-parity.md`.

## A resident spectrum

`VA` lives in one device buffer bound into all three pipelines, with `W3GATH` and `W3SCAT` inside the kernel
(`w3xyp3_va`). The host writes it at the start, and reads it only for an output due at that time, so no copy
happens per step. `spirv_shel` prints the bytes moved (v, `scripts/spirv_pair.sh`):

| Case | Dispatches | To the device | To the host |
|---|---:|---:|---:|
| `ww3_tp1.7` | 6 481 | 72 000 | 25 992 000 |
| `ww3_ts1` storm 6 m | 2 161 | 3 456 | 7 468 416 |
| `ww3_tp2.4` | 60 | 20 949 120 | 649 422 720 |
| `ww3_tp2.15` | 97 | 3 179 520 | 39 744 000 |

"To the device" is one spectrum, plus another for `W3UINI` on a wind start. "To the host" is the outputs. `W3SRCE`'s
scalars, `UST` among them, still return per step, since the host owns them.

## Structured boundary replay

(v) The CPU and RTX 4090 CUDA runs with boundary input, after its end and with the file
missing passed strict comparison against the ww3-gpu Fortran build at `5123f40d`.
See [W3IOBC](W3IOBC.md) for commands. Ice runs are recorded in [W3ULEV](W3ULEV.md).

## Scope of the original CPU Vulkan runs

| Not reached ⚠ | Why |
|---|---|
| A real GPU | CPU Vulkan only |
| PTX execution | `xyp3` and `ktp3` were outside this CPU Vulkan comparison |
| `wind.ww3` | `W3FLDG`'s path ran on `current.ww3` only |
| Water levels, ice, icebergs, boundary input | these runs have no `nest.ww3`, so `W3IOBC` clears `FLBPI` |
| `TRFLAG` 1 and 2 | `ww3_tp2.15` has 4 |
| Track output, partitions, `MPI`, tripole, SMC, unstructured grids | not ported, and refused where they could be asked for |
| `ww3_prep` | its files still come from the Fortran; `ww3_grid` and `ww3_strt` have Rust ports (`WW3_GRID.md`, `WW3_STRT.md`) |

The cell for a point exactly on a node assumes `W3GFCL` walks a bucket's cells in ascending order: verified on
`ww3_tp1.7`, not read from how buckets are filled ⚠. A point near a pole or a branch cut stops the run.

## Timing

None: this is a laptop in Docker, and lavapipe says nothing about a GPU.

## Structured MPI on CUDA

(v) Each rank runs point kernels for its own sea points. Before W3XYP3,
W3GATH packs remote bins on the device and stages them through host memory
for MPI_Alltoallv. Each rank propagates its assigned components. W3SCAT
reverses the exchange. Each rank still allocates the full device spectrum.
The comparison used one RTX 4090 shared by the ranks. Multi-GPU scaling
and GPU-aware MPI remain unverified ⚠.

(v) With ww3-gpu's `switch_lab_mpi` and its Fortran path at `5123f40d`,
CPU and CUDA matched at two and three ranks for `ww3_tp1.1` and
`ww3_tp2.1`, and at four ranks for `ww3_tp2.1`. The latter case writes
no point file. The [shallow boundary case](W3ULEV.md) matched at one
and two ranks, and at two ranks against MetOcean 7.14 `92e2cf66`.

Build the CUDA runner with `--features cuda,mpi` and the CPU shell with
`--features mpi`. Use the matching reference grid and cold restart.
For propagation, use the input namelists with the final restart requested
as in `scripts/ww3_gpu_pair.sh`. For the shallow case also copy the
reference boundary file. Run in fresh directories with absolute paths.

```bash
(cd "$ref" && mpirun -n "$n" "$bin/ww3_shel")
for t in "$cpu" "$cuda"; do
    cp "$ref"/{mod_def.ww3,restart.ww3,ww3_shel.nml} "$t/"
    if test -f "$ref/nest.ww3"; then cp "$ref/nest.ww3" "$t/"; fi
    if test "$t" = "$cpu"; then
        mpirun -n "$n" "$release/ww3_shel" "$t"
    else
        mpirun -n "$n" "$release/cuda_shel" "$cubin" "$t"
    fi
    for f in out_grd out_pnt restart001; do
        if test "$f" = out_pnt && ! test -e "$ref/$f.ww3" && ! test -e "$t/$f.ww3"; then continue; fi
        cmp "$ref/$f.ww3" "$t/$f.ww3" || exit 1
    done
done
```

(v) The short homogeneous-wind replay in [W3OUTG](W3OUTG.md#homogeneous-wind-and-rank-local-vector-groups)
matched MetOcean 7.14 `92e2cf66` and the ww3-gpu Fortran builds at
`c0eacbc4` and `5123f40d` on CPU and
CUDA at two and five ranks. Run the structured MPI
commands above with that case's one-minute stop and final restart. Both
rank counts matched the entire gridded, point and restart files. The
five-rank run exercises a different scalar remainder on each side of the
uneven point distribution.


(v) The full six-hour homogeneous-wind CPU replay also matched MetOcean
7.14 for `out_grd.ww3`, `out_pnt.ww3` and `restart001.ww3`. Use the
`ww3_tp2.15` input folder from that pin and the shared-memory switch.
Apply `scripts/tp215_wind.sed`, keep the original stop time, and request
the final restart at `20140310 060000`. Run the comparison above with
one rank, the serial executables and the reference grid and cold restart.

## Structured switch replays on 2026-12-22

(v) On x86-64 Linux, the Fortran path of ww3-gpu's WW3 `c0eacbc4`,
the Rust CPU shell and the Rust CUDA shell on one RTX 4090 wrote identical
`out_grd.ww3`, `out_pnt.ww3` and `restart001.ww3` for the runs below.
Each shell read the same reference grid and initial restart. These are
short switch checks. They do not establish full-duration parity, performance
or execution of every conditional branch.

| WW3 switch suffix | Case | MPI ranks |
|---|---|---|
| shrd, ompg, gfs | ww3_ts1 at 20 m | serial, one thread |
| mpi, mpi_bt4, st6 | ww3_ts1 at 20 m | 1 |
| mpi_ic1_is1, mpi_ic4 | ww3_ts1 at 20 m with ice | 1 |
| mpi_tr1 | ww3_ts1 at 6 m | 1 |
| mpi_ref1 | ww3_tp1.7 | 2 |
| mpi_bt4, mpi_tr1, st6 | ww3_tp2.15 | 2 |
| mpi_ic1_is1, mpi_ic4 | ww3_tp2.15 with ice | 2 |

Use the `switch_lab_` prefix and the reference build for each row.
Use the input directory and reference preparation from
`scripts/ww3_gpu_pair.sh`. For ww3_ts1 use `default_20`, `default_6`
or `iceweak_20` as indicated. Set the stop and restart to
`19680606 001500` and the field interval to 900 seconds. The grid has one
sea point. WW3 aborts with code 820 at two ranks. For ww3_tp1.7 set the
stop and restart to `20120601 001500`. For ww3_tp2.15 use the short
[W3OUTG procedure](W3OUTG.md#homogeneous-wind-and-rank-local-vector-groups).
For ice, add homogeneous ICE_CONC and ICE_PARAM1 with one ICE record
of 0.3 and one IC1 record of 0.00001 after the three wind records.
For ST6 repeat with `WCC WCF WCH WCM` appended to TYPE%FIELD%LIST.
Use the [MPI commands above](#structured-mpi-on-cuda) with
`OMP_NUM_THREADS=1` and omit the MPI launcher for serial cases.
Require all three output files for these cases.

(v) The first ST6 CUDA run differed at byte 1091 of the ww3_ts1 field
file. The point spectra and final restart matched. In WW3 `c0eacbc4`,
`model/src/w3srcemd.F90:1025-1029,1815-1846` clears all four whitecap
statistics only for ST4. ST6 updates WCH and retains the initial undefined
values for WCC, WCF and WCM. The device binding now initializes that
buffer before the first ST6 source dispatch. Both the one-rank ww3_ts1
and two-rank ww3_tp2.15 runs with those diagnostics passed.
