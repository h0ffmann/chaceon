// SPDX-License-Identifier: MPL-2.0
//! `W3SRCE`, the source-term integrator, with `W3SLN1`, `W3SBT1` and `W3SDB1`. Translated from
//! `model/src/w3srcemd.F90`, `w3sln1md.F90`, `w3sbt1md.F90` and `w3sdb1md.F90` at metocean/WW3 `92e2cf66`,
//! as `switches/switch_chaceon_shrd` builds them (`gfortran -E` gives that text), with MetOcean's
//! `USTAR` floors. The bits are the reference's (`rust/port_report/W3SRCE.md`).
//!
//! `SrceParams::btopt` picks the bottom friction the build's switch picks: `BT1` calls `W3SBT1`,
//! `BT4` calls `W3SBT4` (`w3srcemd.F90:1336-1342`), which also sets `TAUBBL` and `BEDFORM`.
//!
//! `W3SDB1` holds `f64` on the device: `docs/FLOAT_REPRESENTATION_202610.md`. One call of `W3SRCE`
//! keeps no state, so a device runs one invocation per sea point.
#![allow(clippy::assign_op_pattern, unused_assignments)] // `x = x + y` keeps the Fortran line; its macros set every output.

use crate::constants::{DWAT, GRAV, TPI, TPIINV};
use crate::real::{Dbl, Real};
use crate::sbt4::{Sbt4Params, Sbt4Point, Sbt4Tables, w3sbt4};
use crate::sds4::{self, Sds4Params, Sds4Point, w3sds4};
use crate::sin4::{Sin4Out, Sin4Params, Sin4Point, Spr4Out, Spr4Params, Spr4Point, w3sin4, w3spr4};
use crate::snl1::{self, Snl1Params, w3snl1};
use crate::util::{pow3, pow4, sign};
use ww3_libm::{expf, logf, sincosf, sqrtf};

pub const SRCE_DIRECT: i32 = 0;
pub const SRCE_IMP_POST: i32 = 1;
/// `SrceParams::btopt`: the switch `BT1` or `BT4`.
pub const SRCE_BT1: i32 = 1;
pub const SRCE_BT4: i32 = 4;

/// Scalars of `W3GDATMD` that `W3SRCE` and its three small routines read. Shared with the device.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SrceParams {
    pub st6: crate::st6::Params,
    pub fld2: crate::fld2::Params,
    pub refpars: [Real; 10],
    pub tr1: u32,
    pub ice_model: u32,
    pub ic4_bounds: [Real; 2],
    pub nk: i32,
    pub nth: i32,
    pub nspec: i32,
    /// `FDONLY`.
    pub fdonly: u32,
    /// `INFLAGS2(4)`.
    pub inflags2_4: u32,
    pub dmin: Real,
    pub dtmax: Real,
    pub dtmin: Real,
    pub facti1: Real,
    pub facti2: Real,
    pub fachfa: Real,
    pub facp: Real,
    pub xflt: Real,
    pub xrel: Real,
    pub fhmax: Real,
    pub ffxfm: Real,
    pub ffxpm: Real,
    pub ffxfa: Real,
    pub slnc1: Real,
    pub fspm: Real,
    pub fshf: Real,
    pub sbtc1: Real,
    pub sdbc1: Real,
    pub sdbc2: Real,
    pub icescales: [Real; 4],
    pub snl: Snl1Params,
    pub sds: Sds4Params,
    pub sin: Sin4Params,
    pub spr: Spr4Params,
    /// `SRCE_BT1` or `SRCE_BT4`.
    pub btopt: i32,
    /// Read with `BT4` only.
    pub sbt4: Sbt4Params,
}

/// The tables, read-only, one set for the grid.
#[derive(Default)]
pub struct SrceTables<'a> {
    /// `SIG(0:NK+1)`.
    pub sig: &'a [Real],
    pub sig2: &'a [Real],
    pub dden: &'a [Real],
    pub dden2: &'a [Real],
    pub ec2: &'a [Real],
    pub es2: &'a [Real],
    pub esc: &'a [Real],
    pub ecos: &'a [Real],
    pub esin: &'a [Real],
    pub af11: &'a [Real],
    pub pm: &'a [i32],
    pub ic: &'a [i32],
    pub satindices: &'a [i32],
    pub satweights: &'a [Real],
    pub cumulw: &'a [Real],
    pub iktab: &'a [i32],
    pub dcki: &'a [Real],
    pub qbi: &'a [Real],
    pub fwtable: &'a [Real],
    pub tauhft: &'a [Real],
    pub tauhft2: &'a [Real],
    pub taut: &'a [Real],
    /// `ERFTABLE(0:300)` of `W3SBT4MD`, read with `BT4` only.
    pub erftable: &'a [Real],
}

/// The inputs of one call.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SrcePoint {
    pub srce_call: i32,
    pub it: i32,
    pub d_inp: Real,
    pub u10abs: Real,
    pub u10dir: Real,
    pub ustar: Real,
    pub ustdir: Real,
    pub ice: Real,
    pub reflection: crate::ref1::Reflection,
    pub ice_coef: [Real; 2],
    pub dtg: Real,
    pub dair: Real,
    pub coef: Real,
    /// `D50` and `PSIC`, read with `BT4` only.
    pub d50: Real,
    pub psic: Real,
}

/// What one call returns besides `SPEC` and `WHITECAP`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SrceOut {
    pub ustar: Real,
    pub ustdir: Real,
    pub dtdyn: Real,
    pub fcut: Real,
    pub tauwx: Real,
    pub tauwy: Real,
    pub tauox: Real,
    pub tauoy: Real,
    pub tauwix: Real,
    pub tauwiy: Real,
    pub tauwnx: Real,
    pub tauwny: Real,
    pub phiaw: Real,
    pub charn: Real,
    pub tws: Real,
    pub phioc: Real,
    pub phibbl: Real,
    pub taubbl: [Real; 2],
    pub tauice: [Real; 2],
    pub phice: Real,
    pub tauocx: Real,
    pub tauocy: Real,
    pub wnmean: Real,
    pub fpi: Real,
}

/// The automatic arrays, one range per sea point. All but the last four hold `NSPEC` per point.
pub struct SrceWork<'a> {
    pub specinit: &'a mut [Real],
    pub dam: &'a mut [Real],
    pub wn2: &'a mut [Real],
    pub vsln: &'a mut [Real],
    pub vsin: &'a mut [Real],
    pub vdin: &'a mut [Real],
    pub vsnl: &'a mut [Real],
    pub vdnl: &'a mut [Real],
    pub vsds: &'a mut [Real],
    pub vdds: &'a mut [Real],
    pub vsbt: &'a mut [Real],
    pub vdbt: &'a mut [Real],
    pub vsdb: &'a mut [Real],
    pub vddb: &'a mut [Real],
    pub vs: &'a mut [Real],
    pub vd: &'a mut [Real],
    pub brlambda: &'a mut [Real],
    pub llws: &'a mut [u32],
    /// `snl1::work_len`.
    pub w_snl: &'a mut [Real],
    /// `sds4::work_len`.
    pub w_sds: &'a mut [Real],
    pub iw_sds: &'a mut [i32],
    /// `work_small`: `W3SPR4`'s two `NK` arrays, `W3SLN1`'s `NTH` and `NK`, `W3SBT1`'s `NK`.
    pub w_small: &'a mut [Real],
    pub whitecap: &'a mut [Real],
    pub sin_out: &'a mut [Sin4Out],
    pub spr_out: &'a mut [Spr4Out],
    /// `BEDFORM(3)` per point: state, intent `INOUT`, which `BT4` overwrites and `BT1` leaves alone.
    pub bedform: &'a mut [Real],
}

/// Length per point of `SrceWork::w_small`.
#[inline]
pub fn work_small(p: &SrceParams) -> usize {
    (4 * p.nk + p.nth) as usize
}

/// Lengths per point of `w_snl`, `w_sds` and `iw_sds`.
#[inline]
pub fn work_lens(p: &SrceParams) -> (usize, usize, usize) {
    if p.st6.enabled != 0 {
        let n = crate::sin6::work_len(p.nk as usize, p.nspec as usize, p.st6.nk10 as usize);
        return (snl1::work_len(&p.snl), n.max(2 * p.nspec as usize), 1);
    }
    let (lw, li) = sds4::work_len(&p.sds);
    (snl1::work_len(&p.snl), lw.max(crate::fld2::work_len(p)), li)
}

/// `W3SLN1`: one spectrum into `s`, starting at `o`. `w` holds `DIRF(NTH)` and `WNF(NK)`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn w3sln1(
    p: &SrceParams,
    sig: &[Real],
    ecos: &[Real],
    esin: &[Real],
    k: &[Real],
    fhigh: Real,
    ustar: Real,
    usdir: Real,
    s: &mut [Real],
    w: &mut [Real],
    o: usize,
    k_off: usize,
    w_off: usize,
) {
    let (nk, nth) = (p.nk as usize, p.nth as usize);
    let o_wnf = w_off + nth;
    let (sinu, cosu) = sincosf(usdir);
    let mut ith = 0;
    while ith < nth {
        w[w_off + ith] = pow4((ecos[ith] * cosu + esin[ith] * sinu).max(0.));
        ith += 1;
    }
    let fac = p.slnc1 * pow4(ustar);
    let ff1 = p.fspm * GRAV / (28. * ustar);
    let ff2 = p.fshf * sig[nk].min(fhigh);
    let ffilt = ff1.max(ff2).min(2. * sig[nk]);
    let mut ik = 0;
    while ik < nk {
        let rfr = sig[ik + 1] / ffilt;
        w[o_wnf + ik] = if rfr < 0.5 { 0. } else { fac / k[k_off + ik] * expf(-(1. / pow4(rfr))) };
        ik += 1;
    }
    let mut ik = 0;
    while ik < nk {
        let mut ith = 0;
        while ith < nth {
            s[o + ith + ik * nth] = w[o_wnf + ik] * w[w_off + ith];
            ith += 1;
        }
        ik += 1;
    }
}

/// `W3SBT1`: one spectrum. `a`, `s` and `d` start at `o`, `cg` and `wn` at `k_off`, `CBETA` at `w_off`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn w3sbt1(
    p: &SrceParams,
    sig: &[Real],
    a: &[Real],
    cg: &[Real],
    wn: &[Real],
    depth: Real,
    s: &mut [Real],
    d: &mut [Real],
    w: &mut [Real],
    o: usize,
    k_off: usize,
    w_off: usize,
) {
    let (nk, nth, nspec) = (p.nk, p.nth, p.nspec as usize);
    if depth * wn[k_off] > 6. {
        let mut is = 0;
        while is < nspec {
            d[o + is] = 0.;
            s[o + is] = 0.;
            is += 1;
        }
        return;
    }
    let factor = p.sbtc1 / depth;
    let mut ik = 1;
    while ik <= nk {
        let i = (ik - 1) as usize;
        if wn[k_off + i] * depth > 6. {
            break;
        }
        w[w_off + i] = factor * (cg[k_off + i] * wn[k_off + i] / sig[ik as usize] - 0.5).max(0.);
        ik += 1;
    }
    let nscut = ((ik - 1) * nth) as usize;
    let mut is = 0;
    while is < nspec {
        // MAPWN(IS) is the wavenumber index of IS.
        d[o + is] = if is < nscut { w[w_off + is / nth as usize] } else { 0. };
        s[o + is] = d[o + is] * a[o + is];
        is += 1;
    }
}

/// `W3SDB1`: one spectrum. On a spectrum with almost no energy it returns with `s` and `d` untouched,
/// as the Fortran does, so they keep the previous step's values.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn w3sdb1(
    p: &SrceParams,
    a: &[Real],
    depth: Real,
    emean: Real,
    fmean: Real,
    wnmean: Real,
    s: &mut [Real],
    d: &mut [Real],
    o: usize,
) {
    let nspec = p.nspec as usize;
    // DBLE(1.E-15): widened from `f32`.
    let thr = 1.0e-15_f32 as Dbl;
    let mut sum = 0_f32;
    let mut is = 0;
    while is < nspec {
        sum = sum + a[o + is];
        is += 1;
    }
    if (sum as Dbl) < thr {
        return;
    }
    let (sdbc1, sdbc2) = (p.sdbc1 as Dbl, p.sdbc2 as Dbl);
    let hm = if p.fdonly != 0 {
        sdbc2 * depth as Dbl
    } else {
        let wn = wnmean as Dbl;
        sdbc2 / wn * ww3_libm::tanh(wn * depth.max(0.) as Dbl)
    };
    let hrms = ww3_libm::sqrt(8.0 * emean as Dbl);
    let (bb, b);
    if hm > thr {
        bb = hrms * hrms / (hm * hm);
        b = ww3_libm::sqrt(bb);
    } else {
        bb = 0.0;
        b = 0.0;
    }
    let mut q0 = 0.0;
    if b <= 0.5 {
        q0 = 0.0;
    } else if b <= 1.0 {
        let t = 2.0 * b - 1.0;
        q0 = t * t;
    }
    let qb: Dbl;
    if b <= 0.2 {
        qb = 0.0;
    } else if b < 1.0 {
        let arg = ww3_libm::exp((q0 - 1.0) / bb);
        let mut q = q0 - bb * (q0 - arg) / (bb - arg);
        let mut i = 0;
        while i < 3 {
            q = ww3_libm::exp((q - 1.0) / bb);
            i += 1;
        }
        qb = q;
    } else {
        qb = 1.0 - thr;
    }
    let cbj: Dbl;
    if bb > thr && (bb - qb).abs() > thr {
        cbj = if bb < 1.0 { 2.0 * sdbc1 * qb * fmean as Dbl / bb } else { 2.0 * sdbc1 * fmean as Dbl * bb };
    } else {
        cbj = 0.0;
    }
    let dv = (-cbj) as Real;
    let mut is = 0;
    while is < nspec {
        d[o + is] = dv;
        s[o + is] = dv * a[o + is];
        is += 1;
    }
}

/// One sea point: `W3SRCE`. `point` selects its ranges of `spec`, `wn1`, `cg1`, `w` and `out`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn w3srce(
    p: &SrceParams,
    t: &SrceTables,
    pt: &SrcePoint,
    spec: &mut [Real],
    wn1: &[Real],
    cg1: &[Real],
    w: &mut SrceWork,
    out: &mut [SrceOut],
    point: usize,
) {
    let (nk, nth, nspec) = (p.nk, p.nth, p.nspec);
    let so = point * nspec as usize;
    let ko = point * nk as usize;
    let wo = point * 4;
    let (l_snl, l_sds, l_ids) = work_lens(p);
    let (o_snl, o_sds, o_ids) = (point * l_snl, point * l_sds, point * l_ids);
    let o_small = point * work_small(p);
    let o_spr = o_small;
    let o_ln = o_small + 2 * nk as usize;
    let o_bt = o_ln + (nth + nk) as usize;
    let (srce_call, it, u10abs, u10dir, dtg, dair) = (pt.srce_call, pt.it, pt.u10abs, pt.u10dir, pt.dtg, pt.dair);
    let ice_on = p.inflags2_4 != 0;

    macro_rules! ix {
        ($o:expr, $i:expr) => {
            $o + (($i) - 1) as usize
        };
    }
    macro_rules! sp {
        ($is:expr) => {
            spec[ix!(so, $is)]
        };
    }
    macro_rules! wn {
        ($ik:expr) => {
            wn1[ix!(ko, $ik)]
        };
    }
    macro_rules! cg {
        ($ik:expr) => {
            cg1[ix!(ko, $ik)]
        };
    }
    macro_rules! dd {
        ($ik:expr) => {
            t.dden[ix!(0, $ik)]
        };
    }
    macro_rules! sg {
        ($ik:expr) => {
            t.sig[($ik) as usize]
        };
    }
    macro_rules! v {
        ($a:ident, $is:expr) => {
            w.$a[ix!(so, $is)]
        };
    }
    macro_rules! wc {
        ($i:expr) => {
            w.whitecap[wo + $i - 1]
        };
    }

    let depth = p.dmin.max(pt.d_inp);
    macro_rules! scale {
        ($i:expr) => {
            (1. - pt.ice * p.icescales[$i]).min(1.).max(0.)
        };
    }
    let (icescaleln, icescalein, icescalenl, icescaleds): (Real, Real, Real, Real) =
        (scale!(0), scale!(1), scale!(2), scale!(3));
    each!(is, 1, nspec, {
        v!(vsln, is) = 0.;
        v!(vsin, is) = 0.;
        v!(vdin, is) = 0.;
        v!(vsnl, is) = 0.;
        v!(vdnl, is) = 0.;
        v!(vsds, is) = 0.;
        v!(vdds, is) = 0.;
        v!(vsbt, is) = 0.;
        v!(vdbt, is) = 0.;
        v!(vsdb, is) = 0.;
        v!(vddb, is) = 0.;
        v!(brlambda, is) = 0.;
    });
    let drat = dair / DWAT;
    each!(ik, 1, nk, {
        let dam = p.facp / (sg!(ik) * pow3(wn!(ik)));
        let is0 = (ik - 1) * nth;
        each!(ith, 1, nth, {
            v!(dam, ith + is0) = dam;
            v!(wn2, ith + is0) = wn!(ik);
        });
    });

    let mut dtdyn: Real = 0.;
    let mut dttot: Real = 0.;
    let mut nsteps: i32 = 0;
    let mut phiaw: Real = 0.;
    let mut phibbl: Real = 0.;
    let (mut tauwix, mut tauwiy, mut tauwnx, mut tauwny): (Real, Real, Real, Real) = (0., 0., 0., 0.);
    let (mut tauwax, mut tauway): (Real, Real) = (0., 0.);
    let (mut taubbl1, mut taubbl2): (Real, Real) = (0., 0.);
    let (mut tauice1, mut tauice2, mut phice): (Real, Real, Real) = (0., 0., 0.);
    let (mut tauwx, mut tauwy): (Real, Real) = (0., 0.);
    let (mut ustar, mut ustdir) = (pt.ustar, pt.ustdir);
    each!(i, 0, 3, {
        if p.st6.enabled == 0 { w.whitecap[wo + i] = 0.; }
    });
    let (mut emean, mut fmean, mut fmean1, mut wnmean, mut amax): (Real, Real, Real, Real, Real) =
        (0., 0., 0., 0., 0.);
    let (mut cd_unused, mut z0, mut charn, mut fmeanws, mut dlwmean): (Real, Real, Real, Real, Real) =
        (0., 0., 0., 0., 0.);

    // W3SPR4 with this call's state, its outputs back into the locals.
    macro_rules! spr4 {
        () => {
            let q = Spr4Point { u: u10abs, udir: u10dir, ustar, usdir: ustdir, tauwx, tauwy };
            w3spr4(
                &p.spr, t.sig, t.dden, t.ecos, t.esin, t.taut, &*spec, cg1, wn1, &*w.llws, &q, &mut *w.w_small,
                &mut *w.spr_out, so, ko, o_spr, point,
            );
            let r = w.spr_out[point];
            emean = r.emean;
            fmean = r.fmean;
            fmean1 = r.fmean1;
            wnmean = r.wnmean;
            amax = r.amax;
            ustar = r.ustar;
            ustdir = r.usdir;
            cd_unused = r.cd;
            z0 = r.z0;
            charn = r.charn;
            fmeanws = r.fmeanws;
            dlwmean = r.dlwmean;
        };
    }
    macro_rules! sin4 {
        () => {
            let q = Sin4Point { ustar, drat, usdir: u10dir, z0 };
            w3sin4(
                &p.sin, t.sig, t.sig2, t.dden, t.dden2, t.ecos, t.esin, t.fwtable, t.tauhft, t.tauhft2, &*spec,
                cg1, &*w.wn2, &q, &mut *w.vsin, &mut *w.vdin, &mut *w.llws, &mut *w.sin_out, so, ko, point,
            );
            let r = w.sin_out[point];
            tauwx = r.tauwx;
            tauwy = r.tauwy;
            tauwax = r.tauwnx;
            tauway = r.tauwny;
        };
    }

    let st6 = &p.st6;
    macro_rules! spr6 {
        () => {{
            let r = crate::spr6::w3spr6(&st6.means, t.sig, t.dden, t.taut, spec, cg1, wn1, w.w_small, so, ko, o_spr);
            (emean, fmean, wnmean, amax) = (r.emean, r.fmean, r.wnmean, r.amax);
        }};
    }
    let tws;
    if st6.enabled != 0 {
        spr6!();
        let r = crate::flx4::w3flx4(&crate::flx4::Flx4In { zwnd:10., u10:u10abs, u10d:u10dir, flx4a0:st6.drag });
        (ustar, ustdir, cd_unused, z0) = (r.ust, r.ustd, r.cd, r.z0);
        tws = 0.;
    } else {
        if it == 0 {
            each!(is, 1, nspec, {
                v!(llws, is) = 1;
            });
            ustar = if p.sin.ww3_gpu != 0 { 0. } else { 0.001 };
            ustdir = 0.;
        } else {
            spr4!();
            sin4!();
        }
        spr4!();
        tws = 1. / fmeanws;
    }
    each!(is, 1, nspec, {
        v!(specinit, is) = sp!(is);
    });
    // WW3@5123f40d model/src/w3srcemd.F90:1399,2356 divides by USTAR without the MetOcean floor.
    let fage: Real = 0.;
    if p.sin.ww3_gpu == 0 { ustar = ustar.max(0.001); }
    let mut fhigh = ((p.ffxfm + fage) * fmean1.max(fmeanws)).max(p.ffxpm / ustar);

    if st6.enabled != 0 {
        fhigh = if st6.fxfm <= 0. { sg!(nk) } else { (st6.fxfm*fmean).max(st6.fxpm/ustar) };
    }
    let mut hstot: Real;
    let mut phinl: Real = 0.;
    loop {
        nsteps += 1;
        if p.fld2.enabled == 0 {
            w3sln1(
                p, t.sig, t.ecos, t.esin, wn1, fhigh, ustar, u10dir, &mut *w.vsln, &mut *w.w_small, so, ko, o_ln,
            );
        }
        if st6.enabled != 0 {
            let q = crate::sin6::Sin6Point { uabs:u10abs, ustar, usdir:ustdir, cd:cd_unused, dair };
            let r = crate::sin6::input(&st6.input, t.sig2, t.dden2, t.ecos, t.esin, spec, cg1, w.wn2,
                &q, w.vsin, w.vdin, w.w_sds, so, ko, o_sds);
            (tauwx, tauwy, tauwax, tauway) = (r.tauwx, r.tauwy, r.tauwnx, r.tauwny);
            let [base, low, cap, width] = st6.chk;
            let min = if st6.cap == 0 { base } else {
                low + 0.5 * (base-low) * (1.-crate::fork_math::tanh((u10abs-cap)/width, 1))
            };
            let ratio = sqrtf(tauwx*tauwx + tauwy*tauwy) / (ustar*ustar*crate::constants::DAIR);
            charn = min / sqrtf(1. - ratio.min(0.99));
        } else {
            sin4!();
        }
        w3snl1(
            &p.snl, t.sig, t.af11, t.pm, t.ic, &*spec, cg1, wnmean * depth, &mut *w.vsnl, &mut *w.vdnl,
            &mut *w.w_snl, so, ko, o_snl,
        );
        if st6.enabled != 0 {
            crate::sds6::w3sds6(&st6.diss, t.sig2, t.taut, spec, cg1, wn1, w.vsds, w.vdds,
                w.w_sds, so, ko, o_sds);
            if st6.swell_on != 0 {
                // Store the separate swell terms until the ordered source addition.
                crate::swl6::swell(&st6.swell, t.sig, t.dden, spec, cg1, wn1, w.vsbt, w.vdbt, so, ko, 1);
                each!(is, 1, nspec, {
                    w.w_sds[ix!(o_sds, is)] = v!(vsbt, is);
                    w.w_sds[ix!(o_sds + nspec as usize, is)] = v!(vdbt, is);
                });
            }
        } else {
            let sq = Sds4Point { ustar, usdir: ustdir, depth, dair, dlwmean };
            w3sds4(
                &p.sds, t.sig, t.dden, t.ec2, t.es2, t.esc, t.ecos, t.esin, t.satindices, t.satweights, t.cumulw,
                t.iktab, t.dcki, t.qbi, &*spec, wn1, cg1, &sq, &mut *w.vsds, &mut *w.vdds, &mut *w.brlambda,
                &mut *w.whitecap, &mut *w.w_sds, &mut *w.iw_sds, so, ko, wo, o_sds, o_ids,
            );
        }
        if p.tr1 != 0 {
            crate::str1::w3str1(p, t, spec, cg1, wn1, depth, so, ko, w.w_sds, o_sds);
        }
        w3sdb1(p, &*spec, depth, emean, fmean, wnmean, &mut *w.vsdb, &mut *w.vddb, so);
        if p.btopt == SRCE_BT4 {
            // TAUBBL is overwritten on every pass; the last one is what W3SRCE divides by DTG.
            let bt = Sbt4Tables { sig: t.sig, dden: t.dden, ecos: t.ecos, esin: t.esin, fwtable: t.fwtable, erftable: t.erftable };
            let bq = Sbt4Point { depth, d50: pt.d50, psic: pt.psic };
            let r = w3sbt4(
                &p.sbt4, &bt, &*spec, cg1, wn1, &bq, &mut *w.bedform, &mut *w.vsbt, &mut *w.vdbt, &mut *w.w_small,
                so, ko, o_bt, point * 3,
            );
            taubbl1 = r.taubbl[0];
            taubbl2 = r.taubbl[1];
        } else {
            w3sbt1(
                p, t.sig, &*spec, cg1, wn1, depth, &mut *w.vsbt, &mut *w.vdbt, &mut *w.w_small, so, ko, o_bt,
            );
        }

        let nkh = nk.min((p.facti2 + p.facti1 * logf(fhigh.max(1.0e-7))) as i32);
        let nkh1 = nk.min(nkh + 1);
        let nspech = nkh1 * nth;
        let mut dt = (dtg - dttot).min(p.dtmax);
        let afilt = v!(dam, nspec).max(p.xflt * amax);
        if ice_on {
            each!(is, 1, nspech, {
                v!(vsnl, is) = icescalenl * v!(vsnl, is);
                v!(vdnl, is) = icescalenl * v!(vdnl, is);
                v!(vsln, is) = icescaleln * v!(vsln, is);
                v!(vsin, is) = icescalein * v!(vsin, is);
                v!(vdin, is) = icescalein * v!(vdin, is);
                v!(vsds, is) = icescaleds * v!(vsds, is);
                v!(vdds, is) = icescaleds * v!(vdds, is);
            });
        }
        each!(is, 1, nspech, {
            v!(vs, is) = v!(vsln, is) + v!(vsin, is) + v!(vsnl, is) + v!(vsds, is) + v!(vsbt, is);
            v!(vd, is) = v!(vdin, is) + v!(vdnl, is) + v!(vdds, is) + v!(vdbt, is);
            if p.tr1 != 0 || st6.swell_on != 0 {
                v!(vs, is) += w.w_sds[ix!(o_sds, is)];
                v!(vd, is) += w.w_sds[ix!(o_sds + nspec as usize, is)];
            }
            let damax = v!(dam, is).min((p.xrel * v!(specinit, is)).max(afilt));
            let afac = 1. / (v!(vs, is) / damax).abs().max(1.0e-10);
            dt = dt.min(afac / (1. + afac * v!(vd, is).min(0.)).max(1.0e-10));
        });
        dt = dt.max(0.5);
        dtdyn = dtdyn + dt;
        let idt = 1 + (0.99 * (dtg - dttot) / dt) as i32;
        dt = (dtg - dttot) / idt as Real;
        let shave = dt < p.dtmin && dt < dtg - dttot;
        dt = dt.max(p.dtmin.min(dtg - dttot));
        if srce_call == SRCE_IMP_POST {
            dt = dtg;
        }
        let hdt = dt;
        dttot = dttot + dt;

        if srce_call == SRCE_DIRECT {
            if shave {
                each!(is, 1, nspech, {
                    let einc1 = v!(vs, is) * dt / (1. - hdt * v!(vd, is)).max(1.);
                    let einc2 = sign(v!(dam, is).min(einc1.abs()), einc1);
                    sp!(is) = (sp!(is) + einc2).max(0.);
                });
            } else {
                each!(is, 1, nspech, {
                    let einc1 = v!(vs, is) * dt / (1. - hdt * v!(vd, is)).max(1.);
                    sp!(is) = (sp!(is) + einc1).max(0.);
                });
            }
            each!(is, 1, nspech, {
                let einc1 = v!(vsdb, is) * dt / (1. - hdt * v!(vddb, is)).max(1.);
                sp!(is) = (sp!(is) + einc1).max(0.);
            });
            // W3SRCE:1782-1787 applies TR1 again after depth breaking.
            if p.tr1 != 0 {
                each!(is, 1, nspech, {
                    let src = w.w_sds[ix!(o_sds, is)];
                    let diag = w.w_sds[ix!(o_sds + nspec as usize, is)];
                    let inc = src * dt / (1. - hdt * diag).max(1.);
                    sp!(is) = (sp!(is) + inc).max(0.);
                });
            }
        }

        hstot = 0.;
        wc!(3) = 0.;
        each!(ik, 1, nk, {
            let factor = dd!(ik) / cg!(ik);
            each!(ith, 1, nth, {
                let is = (ik - 1) * nth + ith;
                phiaw = phiaw + v!(vsin, is) * dt * factor / (1. - hdt * v!(vdin, is)).max(1.);
                phibbl = phibbl - v!(vsbt, is) * dt * factor / (1. - hdt * v!(vdbt, is)).max(1.);
                phinl = phinl + v!(vsnl, is) * dt * factor / (1. - hdt * v!(vdnl, is)).max(1.);
                if p.fld2.enabled != 0 { hstot += sp!(is) * factor; }
                if v!(vsin, is) > 0. {
                    wc!(3) = wc!(3) + sp!(is) * factor;
                }
            });
        });
        wc!(3) = 4. * sqrtf(wc!(3));
        tauwix = tauwix + tauwx * drat * dt;
        tauwiy = tauwiy + tauwy * drat * dt;
        tauwnx = tauwnx + tauwax * drat * dt;
        tauwny = tauwny + tauway * drat * dt;

        if st6.enabled != 0 {
            spr6!();
            fhigh = if st6.fxfm <= 0. { sg!(nk) } else { sg!(nk).min((st6.fxfm*fmean).max(st6.fxpm/ustar)) };
        } else {
            spr4!();
            let fage = p.ffxfa * crate::fork_math::tanh(0.3 * u10abs * fmeanws * TPI / GRAV, p.sin.ww3_gpu);
            let fh1 = (p.ffxfm + fage) * fmean1;
            if p.sin.ww3_gpu == 0 { ustar = ustar.max(0.001); }
            let fh2 = p.ffxpm / ustar;
            fhigh = sg!(nk).min(fh1.max(fh2));
        }
        let nkh = nkh1.min((p.facti2 + p.facti1 * logf(fhigh.max(1.0e-7))) as i32).max(2);

        if dttot >= 0.9999 * dtg {
            let hm = p.fhmax * crate::fork_math::tanh(wnmean * pt.d_inp.max(0.), p.sin.ww3_gpu) / wnmean.max(1.0e-4);
            let em = hm * hm / 16.;
            if emean > em && emean > 1.0e-30 {
                each!(is, 1, nspec, {
                    sp!(is) = sp!(is) / emean * em;
                });
                emean = em;
            }
        }

        // SEED precedes the diagnostic tail (W3SRCE:1970-1985).
        if p.fld2.enabled != 0 {
            each!(ik, nkh.min(nk), nk, {
                let uc = p.fld2.facsd * GRAV / sg!(ik);
                let k = wn!(ik);
                let mut level = (u10abs / uc - 1.).max(0.).min(1.) * 6.25e-4 / (k*k*k) / sg!(ik);
                if ice_on { level *= 1. - pt.ice; }
                each!(ith, 1, nth, {
                    let theta = p.sin.dth * (p.fld2.thoff + (ith-1) as Real);
                    let c = sincosf(u10dir - theta).1.max(0.);
                    let is = ith + (ik - 1) * nth;
                    sp!(is) = sp!(is).max(level * (c*c));
                });
            });
        }
        each!(ik, nkh + 1, nk, {
            each!(ith, 1, nth, {
                sp!(ith + (ik - 1) * nth) = sp!(ith + (ik - 2) * nth) * p.fachfa + 0.;
            });
        });

        if st6.enabled == 0 { sin4!(); }
        if srce_call == SRCE_IMP_POST {
            break;
        }
        if dttot >= 0.9999 * dtg {
            break;
        }
    }

    dtdyn = dtdyn / nsteps.max(1) as Real;
    let fcut = fhigh * TPIINV;

    let (mut efinish, mut mwxfinish, mut mwyfinish): (Real, Real, Real) = (0., 0., 0.);
    each!(ik, 1, nk, {
        let (mut eband, mut a1band, mut b1band): (Real, Real, Real) = (0., 0., 0.);
        each!(ith, 1, nth, {
            let is = ith + (ik - 1) * nth;
            let diff = v!(specinit, is) - sp!(is);
            eband = eband + diff;
            a1band = a1band + diff * t.ecos[ix!(0, ith)];
            b1band = b1band + diff * t.esin[ix!(0, ith)];
        });
        efinish = efinish + eband * dd!(ik) / cg!(ik);
        mwxfinish = mwxfinish + a1band * dd!(ik) / cg!(ik) * wn!(ik) / sg!(ik);
        mwyfinish = mwyfinish + b1band * dd!(ik) / cg!(ik) * wn!(ik) / sg!(ik);
    });

    let tauox = (GRAV * mwxfinish + tauwix - taubbl1) / dtg;
    let tauoy = (GRAV * mwyfinish + tauwiy - taubbl2) / dtg;
    tauwix = tauwix / dtg;
    tauwiy = tauwiy / dtg;
    tauwnx = tauwnx / dtg;
    tauwny = tauwny / dtg;
    let (sn, cs) = sincosf(ustdir);
    let tauocx = dair * pt.coef * pt.coef * ustar * ustar * cs + DWAT * (tauox - tauwix);
    let tauocy = dair * pt.coef * pt.coef * ustar * ustar * sn + DWAT * (tauoy - tauwiy);
    let phioc = DWAT * GRAV * (efinish + phiaw - phibbl) / dtg;
    let phiaw_out = DWAT * GRAV * phiaw / dtg;
    let phibbl_out = DWAT * GRAV * phibbl / dtg;

    // W3SRCE:2170-2212. IS1 returns VSIR only, leaving VDIR zero.
    if ice_on && pt.ice > 0. {
        each!(ik, 1, nk, {
            // W3SIC1:324-329 and W3SIC4:541-544,752-756 (method 1).
            let ki = if p.ice_model == 4 {
                if sg!(ik) / TPI < p.ic4_bounds[0] {
                    p.ic4_bounds[1]
                } else {
                    0.5 * expf(-pt.ice_coef[0] * TPI / sg!(ik) - pt.ice_coef[1])
                }
            } else if p.ice_model == 1 { pt.ice_coef[0] } else { 0. };
            let diag = -2. * cg!(ik) * ki;
            let att = if p.ice_model == 0 { 1. } else { expf(pt.ice * diag * dtg) };
            let factor = dd!(ik) / cg!(ik);
            let factor2 = factor * GRAV * wn!(ik) / sg!(ik);
            each!(ith, 1, nth, {
                let is = ith + (ik - 1) * nth;
                let before = sp!(is);
                sp!(is) = att * before;
                let delta = sp!(is) - before;
                phice = phice + delta * factor;
                tauice1 = tauice1 - delta * factor2 * t.ecos[ix!(0, is)];
                tauice2 = tauice2 - delta * factor2 * t.esin[ix!(0, is)];
            });
        });
        phice = -1. * DWAT * GRAV * phice / dtg;
        tauice1 = tauice1 / dtg;
        tauice2 = tauice2 / dtg;
    }

    let mut fpi = 0.;
    if p.fld2.enabled != 0 {
        fpi = crate::fld2::calc_fpi(p, t, w.vsin, cg1, so, ko);
        if u10abs > 10. && 4. * sqrtf(hstot) > 0.5 {
            (ustar, ustdir, charn) = crate::fld2::stress(p, t, pt, spec, so, depth, (fpi/TPI).min(2.), w.w_sds, o_sds);
        } else {
            charn = p.fld2.tail[3];
        }
    }
    let r = &pt.reflection;
    if r.c[0] > 0. || r.c[1] > 0. || (r.c[3] > 0. && r.berg > 0.) {
        crate::ref1::reflect(p, t, r, spec, cg1, so, ko, w.vs, dtg);
    }
    if it == 0 {
        each!(is, 1, nspec, {
            sp!(is) = v!(specinit, is);
        });
    }
    each!(is, 1, nspec, {
        sp!(is) = sp!(is).max(0.);
    });

    let _ = (fmean, cd_unused, phinl);
    out[point] = SrceOut {
        ustar,
        ustdir,
        dtdyn,
        fcut,
        tauwx,
        tauwy,
        tauox,
        tauoy,
        tauwix,
        tauwiy,
        tauwnx,
        tauwny,
        phiaw: phiaw_out,
        charn,
        tws,
        phioc,
        phibbl: phibbl_out,
        taubbl: [taubbl1 / dtg, taubbl2 / dtg],
        tauice: [tauice1, tauice2],
        phice,
        tauocx,
        tauocy,
        wnmean,
        fpi,
    };
}
