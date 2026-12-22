# W3OUTG and W3IOGO: field output

`rust/crates/ww3-host/src/iogo.rs` translates `W3OUTG`, `W3IOGO`, `CALC_WBT` and the `USF` path of
`CALC_U3STOKES`, and writes `out_grd.ww3`. `W3CFLXY` is in `shel.rs`.

**Status: `host`.** This code runs on the host and has no device form.

`out_grd.ww3` is byte-identical on every case of `W3PRO3.md` and all 18 `ww3_ts1` variants (v, `just tp-all`,
`just ts1-pair`). The field lists of those cases reach these names: `DPT CUR WND ICE WLV HS T02 T0M1 T01 FP
DIR SPR DP HIG MXE MXES MXH MXHC SDMH SDMHC WBT EF TH1M STH1M MSS MSD WCC WCF WCH WCM FAW FOC TAW CHA FWS TWO BHD
SXY USS USF FC CFX P2L`. `P2L` is cleared when `mod_def.ww3` gives it no bounds, as `W3FLGRDUPDT` does.

The ww3-gpu version of `tp2.3` also requests `TH2M` and `STH2M` (v, [ww3-gpu comparisons](../../docs/log/2026-12-21-ww3-gpu-matrix.md)).

## Written, and no case asks for it ⚠

`AST LM TP UST CGE TWA TUS P2S ABR UBR FBB MSC MCD QP DTD`. A field outside `IDS` in `iogo.rs` stops the run
with its name: `WN`, `USP` and the rest.

## What it took

- `W3IOGO` loops `IFI` outside `IFJ`, and a field is one record per array.
- `W3IOGO` blanks fields to `UNDEF` at dry points, and a shorter list also at `MAPSTA = 2`, and it writes `UST`
  back as `UNDEF` at dry points, which a later restart keeps.
- WW3 ends with `EET1 = ET1 + FT1*EBAND**2`, so `QP` starts from `ET1` and what the loop summed into `EET1` is
  lost. It is translated as written.
- gfortran joins `COS(UD)` and `SIN(UD)` into one `sincosf`.
- `ESIG**4.` has a real exponent, so `CALC_WBT` keeps `powf`.

## Homogeneous wind and rank-local vector groups

(v) With ww3-gpu's Fortran path at `5123f40d` and the homogeneous
`ww3_tp2.15` winds, the first difference was byte 15946 of
`out_grd.ww3`, the first MXE value. The point file and final restart
already matched. In `model/src/w3iogomd.F90:1714,1732-1744`, the optimized
build calls four-lane sine and cosine across JSEA. Rust now uses the
corresponding glibc 2.44 lane arithmetic from ww3-gpu's
`kokkos/tools/libm_bits/glibc_mathf.hpp:505-556` and scalar calls for
the remainder. The six-hour single-rank CPU replay matched the grid,
both restarts and both output files.

(v) With two ranks, W3UINI also needs the local JSEA and NSEAL for EXP
(`model/src/w3updtmd.F90:1225-1238`). Using the global count first
changed HS at byte 11478. With local counts the CPU run matched
`out_grd.ww3`, `out_pnt.ww3` and `restart001.ww3` with two and five
ranks. Five ranks give uneven ownership of the 276 sea points.

Use the matching `switch_lab_shrd` or `switch_lab_mpi` build. For the
short MPI run, apply `scripts/tp215_wind.sed` to the regtest shell
namelist and set DOMAIN%STOP and the restart date to `20140310 000100`.
Keep the forcing dates unchanged. Use a fresh reference directory beside
the regtest input folder and the grid and cold restart from that build.

```bash
objdump -d --disassemble=__w3iogomd_MOD_w3outg "$bin/ww3_shel" | grep -E 'sinf|cosf'
objdump -d --disassemble=__w3updtmd_MOD_w3uini "$bin/ww3_shel" | grep expf
bash scripts/ww3_gpu_pair.sh "$fork" "$serial_bin" tp2.15
(cd "$ref" && mpirun -n "$n" "$bin/ww3_shel")
cp "$ref"/{mod_def.ww3,restart.ww3,ww3_shel.nml} "$cpu/"
mpirun -n "$n" "$release/ww3_shel" "$cpu"
for f in out_grd out_pnt restart001; do
    cmp "$ref/$f.ww3" "$cpu/$f.ww3" || exit 1
done
```
