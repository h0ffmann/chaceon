// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 model/src/w3str1md.F90:183-543, lumped triad interactions.
//! After W3SDS4 its scratch holds S, D, SA, EB and one directional E.
use crate::constants::{GRAV, PI, TPI};
use crate::srce::{SrceParams, SrceTables};
use crate::real::Real;
use ww3_libm::{logf, sincosf, sqrtf};

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn w3str1(p: &SrceParams, t: &SrceTables, a: &[Real], cg: &[Real], wn: &[Real],
              depth: Real, so: usize, ko: usize, w: &mut [Real], o: usize) {
    let (nk, nth, ns) = (p.nk as usize, p.nth as usize, p.nspec as usize);
    let (d, sa, eb, e) = (o + ns, o + 2 * ns, o + 3 * ns, o + 3 * ns + nk);
    let mut peak = 0_f32;
    each!(i, 0, ns - 1, {
        w[o + i] = 0.;
        w[d + i] = 0.;
        w[sa + i] = 0.;
        peak = peak.max(a[so + i]);
    });
    if peak < Real::MIN_POSITIVE || nk < 4 { return; }
    let (mut emean, mut sigm01) = (0., 0.);
    each!(k, 0, nk - 1, {
        let mut sum = 0.;
        each!(j, 0, nth - 1, { sum += a[so + k * nth + j]; });
        w[eb + k] = sum * t.dden[k] / cg[ko + k];
        emean += w[eb + k];
        sigm01 += w[eb + k] * t.sig[k + 1];
    });
    let band = w[eb + nk - 1] / t.dden[nk - 1];
    emean += band * p.spr.fte;
    sigm01 = (sigm01 + band * p.spr.ftf) / emean;
    let hs = 4. * sqrtf(emean.max(0.));
    let dep2 = depth * depth;
    let ursell = (GRAV * hs) / (2. * sqrtf(2.) * (sigm01 * sigm01) * dep2);
    if !(ursell >= 0.01) { return; }

    let xis = t.sig[nk / 2] / t.sig[nk / 2 - 1];
    let isp = (core::f32::consts::LN_2 / logf(xis)) as i32;
    let isp1 = isp + 1;
    let lo = crate::sds6::powi(xis, isp);
    let hi = crate::sds6::powi(xis, isp1);
    let wisp = (2. - lo) / (hi - lo);
    let wism = (1. / lo - 0.5) / (1. / lo - 1. / hi);
    let (ip, ip1) = (isp as usize, isp1 as usize);
    let mut limit = ip1;
    each!(ik, 1, nk, {
        if t.sig[ik] < 10. * sigm01 { limit = limit.max(ik); }
    });
    let biph = (0.5 * PI) * (crate::fork_math::tanh(0.2 / ursell, 1) - 1.);
    let sinbph = sincosf(biph).0.abs();
    let gd = GRAV * depth;
    each!(j, 0, nth - 1, {
        each!(k, 0, nk - 1, {
            w[e + k] = a[so + k * nth + j] * TPI * t.sig[k + 1] / cg[ko + k];
        });
        each!(k, ip1, limit.min(nk) - 1, {
            let w0 = t.sig[k + 1];
            let wn0 = wn[ko + k];
            let em = wism * w[e + k - ip1] + (1. - wism) * w[e + k - ip];
            let wm = wism * t.sig[k + 1 - ip1] + (1. - wism) * t.sig[k + 1 - ip];
            let wnm = wism * wn[ko + k - ip1] + (1. - wism) * wn[ko + k - ip];
            let cm = wm / wnm;
            let aux1 = (wnm * wnm) * (gd + 2. * (cm * cm));
            let aux2 = wn0 * depth * (gd + (2. / 15.) * GRAV * (dep2 * depth) * (wn0 * wn0)
                                      - (2. / 5.) * (w0 * w0) * dep2);
            let r = aux1 / aux2;
            let ft = (w0 / wn0) * cg[ko + k] * (r * r) * sinbph;
            w[sa + k * nth + j] = (ft * (em * em - 2. * em * w[e + k])).max(0.);
        });
    });
    // The Fortran zeroes SA up to band 100. Outside NK its entries stay zero.
    each!(k, 0, nk - 2, {
        let jac = t.sig[k + 1] * TPI / cg[ko + k];
        each!(j, 0, nth - 1, {
            let i = k * nth + j;
            if a[so + i] > 1e-12 {
                let high = if k + ip1 < nk { w[sa + i + ip1 * nth] } else { 0. };
                let low = if k + ip < nk { w[sa + i + ip * nth] } else { 0. };
                let stri = w[sa + i] - 2. * (wisp * high + (1. - wisp) * low);
                w[d + i] = stri / (a[so + i] * jac);
                w[o + i] = stri / jac;
            }
        });
    });
}
