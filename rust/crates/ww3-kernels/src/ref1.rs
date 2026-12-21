// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 w3ref1md.F90:258-653, structured W3SREF.
use crate::constants::{TPI, TPIINV};
use crate::srce::{SrceParams, SrceTables};
use ww3_libm::{expf, powf};

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Reflection {
    pub c: [f32; 4],
    pub d: [i32; 6],
    pub dx: f32,
    pub dy: f32,
    pub tx: f32,
    pub ty: f32,
    pub berg: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn reflect(
    p: &SrceParams,
    t: &SrceTables,
    r: &Reflection,
    a: &mut [f32],
    cg: &[f32],
    so: usize,
    ko: usize,
    s: &mut [f32],
    dt: f32,
) {
    let (nk, n) = (p.nk as usize, p.nth as usize);
    let q = &p.refpars;
    let c = &r.c;
    let d = &r.d;
    let (mut e, mut f) = (0., 0.);
    each!(k, 0, nk - 1, {
        let mut band = 0.;
        each!(j, 0, n - 1, {
            let i = so + k * n + j;
            band += a[i];
            s[i] = 0.;
        });
        band = band * t.dden[k] / cg[ko + k];
        e += band;
        f += band / t.sig[k + 1];
    });
    f = (TPIINV * (e / f.max(1e-7))).max(t.sig[1]);
    let exponent = crate::nint(q[7]);
    let ramp = |slope: f32, coef: f32| {
        let sl = slope.max(0.001);
        let sq = sl * sl;
        let ff = f.max(0.001) * f.max(0.001);
        let miche = f32::from_bits(0x3c1d8b6f) * (sq * (sl * sq)) / (e.max(1e-4) * (ff * ff));
        (coef * (crate::fork_math::log10(miche, 1) + 4.5) + 1.5 * miche).max(0.005)
    };
    let base = if q[5] > 0. { ramp(c[2], 0.07) } else { 1. };
    fn gain(f: f32, sig: f32, power: f32) -> f32 { powf((0.75 * TPI * f / sig).max(1.), power) }
    let fac1 = 1. / (0.5 * n as f32);
    if c[0] > 0. {
        let fac2 = 1.57 / (0.5 * n as f32);
        let mut sum = 0.;
        each!(j, 0, n - 1, {
            sum += crate::sds6::powi(t.ecos[j].abs(), exponent);
        });
        let fac3 = 2. / sum;
        let normal = d[0] as usize;
        each!(k, 0, nk - 1, {
            let coeff = if q[5] > 0. {
                q[8].min(c[0] * (gain(f, t.sig[k + 1], q[9]) * base))
            } else {
                c[0]
            };
            each!(j, 1, n, {
                let flux = coeff * a[so + k * n + j - 1];
                if t.ecos[j.abs_diff(normal) % n] > 0. && flux > 0. {
                    let mirror = 1 + (n / 2 + n + 2 * normal - j - 1) % n;
                    each!(l, 1, n, {
                        let cos = t.ecos[l.abs_diff(mirror) % n];
                        if t.ecos[l.abs_diff(normal) % n] < 0. && cos > 0. {
                            let x = (n + l - d[4] as usize - 1) % n;
                            let y = (n + l - d[5] as usize - 1) % n;
                            let rx = d[2] as f32 * flux * cg[ko + k] * (t.ecos[x] / r.dx).abs();
                            let ry = d[3] as f32 * flux * cg[ko + k] * (t.esin[y] / r.dy).abs();
                            let i = so + k * n + l - 1;
                            s[i] = match d[1] {
                                0 => s[i] + rx * fac1 + ry * fac1,
                                1 => s[i] + rx * cos * fac2 + ry * cos * fac2,
                                _ => {
                                    let w = crate::sds6::powi(cos, exponent);
                                    s[i] + rx * w * fac3 + ry * w * fac3
                                }
                            };
                        }
                    });
                }
            });
        });
    }
    if (q[1] > 0. && r.tx + r.ty < 2.) || (q[3] > 0. && r.berg > 0.) {
        let (b, h) = if q[5] > 0. {
            let g = gain(f, t.sig[nk + 1], q[9]);
            (q[8].min(c[1] * (g * base)), q[8].min(g * ramp(c[3], 0.007)))
        } else {
            (c[1], c[3])
        };
        let part = |tr: f32, dist: f32| {
            b * q[1] * (1. - tr).min(1.).max(0.)
                + h * q[3] * (1. - expf(-(r.berg * dist * 1e-4))).min(1.).max(0.)
        };
        let (x, y) = (part(r.tx, r.dx), part(r.ty, r.dy));
        each!(k, 0, nk - 1, {
            each!(j, 0, n - 1, {
                let v = a[so + k * n + j];
                if v > 0. {
                    each!(l, 0, n - 1, {
                        if t.ecos[(n + l - j) % n] < 0. {
                            let i = so + k * n + l;
                            s[i] = s[i]
                                + cg[ko + k] * x * v * (t.ecos[l] / r.dx).abs() * fac1
                                + cg[ko + k] * y * v * (t.esin[l] / r.dy).abs() * fac1;
                        }
                    });
                }
            });
        });
    }
    each!(i, so, so + nk * n - 1, {
        a[i] += dt * s[i];
    });
}
