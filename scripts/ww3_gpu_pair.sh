#!/usr/bin/env bash
# Compare real regtests with the Fortran path in a built ww3-gpu executable.
# Usage: bash scripts/ww3_gpu_pair.sh WW3_ROOT WW3_BIN [CASE ...]
set -euo pipefail
src=$(realpath "${1:?WW3 source directory}")
bin=$(realpath "${2:?ww3-gpu executable directory}")
shift 2
grid_args=(--ww3-gpu)
if [[ -n ${CHACEON_SWITCH:-} ]]; then
    grid_args=(--switch "$(realpath "$CHACEON_SWITCH")")
fi
launcher=()
if [[ -n ${CHACEON_RANKS:-} ]]; then
    launcher=(mpirun -n "$CHACEON_RANKS")
fi
cd "$(dirname "$0")/.."
base=$PWD
b=$base/rust/target/release
mkdir -p work
root=$(mktemp -d "$base/work/ww3-gpu.XXXXXX")
echo "Runs in $root"
export OMP_NUM_THREADS=1 OMP_PROC_BIND=false WW_KOKKOS_ALL=0
cases=(default_{2500,20,8,6} calm_2500 light_2500 storm_{6,2500} strain_20 isotropic_20
        circle_2500 t700_{2500,8} romero2_20 filipot_{2500,20} noshelter_2500
        flatswell_2500 sharp_2500 tp1.{1..10} tp2.{1..4} tp2.4_curv tp2.15 leg1 leg2)
if (($# == 0)); then set -- "${cases[@]}"; fi
cases+=(tp2.6_pdlib ice1_20 ice1dated_20 ice1zero_20 ice1storm_20 iceweak_20)
for tag in "$@"; do
    if [[ " ${cases[*]} " != *" $tag "* || $tag == *" "* ]]; then
        echo "Unknown case $tag" >&2
        exit 2
    fi
    case_name=ww3_ts1
    suffix=''
    case "$tag" in
        leg1|leg2) case_name=ww3_tp2.15 ;;
        tp2.6_pdlib) case_name=ww3_tp2.6; suffix=_pdlib ;;
        tp2.4_curv) case_name=ww3_tp2.4; suffix=_curv ;;
        tp[12].[0-9]|tp1.10|tp2.15) case_name=ww3_$tag ;;
        *_*)
            # ts1_variants.sh reads variant and assigns wind and sds4.
            # shellcheck disable=SC2034
            variant=${tag%_*}
            depth=${tag##*_}
            if [[ $variant == isotropic || $variant == iceweak ]]; then variant=default; fi
            # shellcheck disable=SC1091
            source "$base/scripts/ts1_variants.sh"
            if [[ $tag == iceweak_20 ]]; then ice1="0.3:0.00001"; fi
            if [[ $tag == isotropic_20 ]]; then sds4='&SDS4 SDSCUM=0.4 /'; fi
            ;;
    esac
    mkdir "$root/$tag"
    cd "$root/$tag"
    mkdir ref rust
    cp -RL "$src/regtests/$case_name/input" input
    cp "input/ww3_grid$suffix.nml" ref/ww3_grid.nml
    cp input/{ww3_shel.nml,ww3_strt.inp} ref/
    if [[ $case_name == ww3_ts1 ]]; then
        sed -i "s/DEPTH%SF        =  -2500\./DEPTH%SF        =  -$depth./" ref/ww3_grid.nml
        # shellcheck disable=SC2154
        sed -i "s/VALUE1      = 12\./VALUE1      = $wind./" ref/ww3_shel.nml
        if [[ -n $sds4 ]]; then
            sed -i "/END OF NAMELISTS/i $sds4" input/namelists_HOMOGENEOUS.nml
        fi
    fi
    if [[ $case_name == ww3_ts1 && -n ${ice1:-} ]]; then
        sh "$base/regtests/capture/ice1_shel.sh" ref/ww3_shel.nml "$ice1"
    fi
    if [[ -f input/track_i.ww3 ]]; then cp input/track_i.ww3 ref/; fi
    if [[ $tag == tp1.6 ]]; then cp input/ww3_prep_curr.inp ref/ww3_prep.inp; fi
    if [[ $case_name == ww3_tp2.15 ]]; then
        sed -i -f "$base/scripts/tp215_wind.sed" ref/ww3_shel.nml
    fi
    case "$tag" in
        leg1) sed -i '/DOMAIN%STOP/s/060000/020000/' ref/ww3_shel.nml ;;
        leg2) sed -i '/DOMAIN%START/s/000000/020000/' ref/ww3_shel.nml ;;
    esac
    stop=$(sed -n 's/.*DOMAIN%STOP *= *.\([0-9]* [0-9]*\).*/\1/p' ref/ww3_shel.nml)
    stop=${stop:-19680607 000000}
    sed -i "/DATE%RESTART/d; /^&OUTPUT_DATE_NML/a\  DATE%RESTART = '$stop' '3600' '$stop'" ref/ww3_shel.nml
    cp ref/* rust/
    for side in ref rust; do
        (
            cd "$side"
            if [[ $side == ref ]]; then
                run() { "$bin/ww3_$1" >"$1.log" 2>&1; }
            else
                run() { "$b/ww3_$1" "${@:2}" "$PWD" >"$1.log" 2>&1; }
            fi
            run grid "${grid_args[@]}"
            if [[ -f ww3_prep.inp ]]; then run prep; fi
            if [[ $tag == leg2 ]]; then
                cp "$root/leg1/$side/restart001.ww3" restart.ww3
            else
                run strt
            fi
            if [[ $side == ref ]]; then
                "${launcher[@]}" "$bin/ww3_shel" >shel.log 2>&1
            else
                "${launcher[@]}" "$b/ww3_shel" "$PWD" >shel.log 2>&1
            fi
        )
    done
    for file in mod_def restart restart001 out_grd current out_pnt track_o; do
        case "$file" in
            current|out_pnt|track_o)
                if [[ ! -e ref/$file.ww3 && ! -e rust/$file.ww3 ]]; then continue; fi ;;
        esac
        cmp "ref/$file.ww3" "rust/$file.ww3"
    done
    echo "$tag identical"
done
