# 2026-12-21. Shallow water, spectral output and wind starts

The reference is ww3-gpu `e488eea` with WW3 `c0eacbc4` and the
`ST4 NL1 BT1 DB1 PR3 WNT1` switch in its CUDA build. The host comparisons
select the Fortran path of that executable with `WW_KOKKOS_ALL=0`.
The supervised CUDA comparisons select the resident kernels separately.

## Reproduce the host comparisons

Set `WW3_GPU` to the ww3-gpu checkout with the built reference. On this
x86-64 host the CUDA executable needs the system driver in place of the
link-time stub even when the kernels are off.

```bash
set -eu
bin=$WW3_GPU/build/ww3-gpu-cuda/ww3/bin
export CHACEON_LIBMVEC=$(ldd "$bin/ww3_shel" | awk '/libmvec.so.1 =>/ {print $3}')
(cd rust && cargo build --release -p ww3_grid -p ww3_prep -p ww3_strt -p ww3_shel)
LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libcuda.so.1 \
    bash scripts/ww3_gpu_pair.sh "$WW3_GPU/WW3" "$bin"
```

(v) All 37 runs matched, with 183 nonempty file pairs. The 19 source-term
runs and 18 propagation runs include the two restart legs. Each produced
a model definition, starting restart, ending restart and gridded output.
There were 33 point files, one track output and one current file. To repeat
the count and byte comparison, set `runs` to the printed directory.

```bash
set -eu
pairs=0
for d in "$runs"/*; do
    for file in mod_def restart restart001 out_grd out_pnt track_o current; do
        a=$d/ref/$file.ww3
        b=$d/rust/$file.ww3
        if [[ ! -e $a && ! -e $b ]]; then continue; fi
        test -s "$a"
        test -s "$b"
        cmp "$a" "$b"
        pairs=$((pairs+1))
    done
done
echo "$pairs file pairs"
```

Each case starts in a fresh directory. The two programs independently make
the model definition, forcing where needed, and initial restart. The second
leg of `tp2.15` reads each program's own first-leg restart. The script uses
`cmp` on the grid, current, initial and final restarts, gridded fields,
point spectra and track output as applicable. It stops on a missing required
file or a difference. It leaves the files under `work/` for inspection.

The source-term cases vary depth, wind and the ST4 namelist. The propagation
cases follow [tp_all.sh](../../scripts/tp_all.sh). The repository lacks the
external wind file for `tp2.15`, so [the existing substitution](../../scripts/tp215_wind.sed)
supplies three dated winds. The continuous run lasts six hours. The restart
splits it at hour two. Append `tp2.15 leg1 leg2` to the command to select
only these runs.

## Arithmetic at the WW3 pin

- `model/src/w3dispmd.F90:315-333,659-677` builds the dispersion table.
  A different rounded hyperbolic tangent changed group velocity before
  the first source call at 6 m. The fork path uses the same Rust function
  in the dispersion and Filipot tables.
- `model/src/w3src4md.F90:296-301,2228-2254,2485-2516` computes the mean
  direction and Romero modulation. The frequency factor rounds before the
  directional sum. The long-wave slope uses first directional moments.
- `model/src/w3src4md.F90:1252-1277,2218,2477,2539-2559` selects directional
  or isotropic cumulative breaking and converts the Filipot diagonal to
  the source. The positive coefficient does not populate the directional
  table. The source routine recomputes the frequency offset in both cases.
- `model/src/w3iogomd.F90:1521-1522,1682-1685,3266-3271` gives the second
  directional moment and spread requested by `tp2.3`.
- `model/src/w3updtmd.F90:1225-1253` initializes the wind spectrum.
  The optimized executable groups exponentials by sea point and cosines
  by direction (v, command below). Rust evaluates each lane in that order
  and uses scalar math for each remainder.

```bash
objdump -d --disassemble=__w3updtmd_MOD_w3uini "$bin/ww3_shel" |
    grep -E 'call.*(expf|cosf)'
```

## Hardware comparisons

(v) On the RTX 4090 the resident ww3-gpu run and the Rust CUDA run agreed
byte for byte on smoke and full, including the final restart and NetCDF.
Smoke also writes point spectra. Follow the [CUDA commands](2026-12-21-ww3-gpu.md)
with `GPU_BUILD=$WW3_GPU/build/ww3-gpu-cuda`. This comparison covers those
switches and inputs. Other switches, distributed runs and other GPU models
remain unverified ⚠.

### Reproduce the additional supervised CUDA comparisons

Set `runs` to the directory printed by the host command above. Use the
same grid, starting sea state and namelist as the host comparison. Build
the Rust CUDA runner and cubin together as in the hardware instructions
above. Each program writes into a new directory. The reference log must
confirm that Kokkos ran the source integration.

```bash
set -eu
b=$PWD/rust/target/release
cubin=$PWD/rust/gpu-cuda/out/chaceon_sm89.cubin
for tag in default_6 t700_8 romero2_20 filipot_20 strain_20 isotropic_20; do
    d=$runs/$tag
    mkdir "$d/resident" "$d/cuda"
    for side in resident cuda; do
        cp "$d/ref"/{ww3_shel.nml,mod_def.ww3,restart.ww3} "$d/$side/"
    done
    (cd "$d/resident"
     export LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libcuda.so.1
     export OMP_PROC_BIND=false OMP_NUM_THREADS=1
     WW_KOKKOS_ALL=0 WW_KOKKOS_SRCE=1 WW_KOKKOS_XYP3=1 WW_KOKKOS_KTP3=1 \
       WW_KOKKOS_OUTG=1 WW_KOKKOS_IOPE=1 WW_KOKKOS_UPDV=1 WW_KOKKOS_CPRT=1 \
       WW_KOKKOS_VA_POISON=1 "$bin/ww3_shel"
     grep 'Kokkos W3SRCE .*enabled' log.ww3)
    "$b/cuda_shel" "$cubin" "$d/cuda"
    for file in out_grd out_pnt restart001; do
        cmp "$d/ref/$file.ww3" "$d/resident/$file.ww3"
        cmp "$d/resident/$file.ww3" "$d/cuda/$file.ww3"
    done
done
```

### Filipot whitecap moment

The first CUDA comparison of `filipot_20` matched the point spectrum and
restart but differed in the gridded whitecap moment (`WCM`). Setting
`SDSC2=0` makes `BRM12/SSDSC(2)` invalid in WW3 `c0eacbc4`,
`model/src/w3src4md.F90:2595-2598`. The x86 reference produced
`0xffc00000` and CUDA produced `0x7fffffff`. Both encode NaN.

The Rust kernel follows ww3-gpu `e488eea`,
`kokkos/src/ww_kokkos/st4_sds4.hpp:692-698`. Immediately after the
whitecap sum it changes only the CUDA canonical NaN in that diagnostic
to the x86 encoding. Finite values pass through unchanged. The file
writer and the byte comparison see the kernel result without any
postprocessing. The diagnostic remains undefined for this input.

(v) All six additional cases matched across the Fortran reference,
resident Kokkos and Rust CUDA on the RTX 4090. The comparison included
`out_grd.ww3`, `out_pnt.ww3` and `restart001.ww3` for every case.
After the CUDA-only change above, the complete Filipot, smoke and full
runs were repeated. All three matched, including both NetCDF exports
requested by smoke and full.
