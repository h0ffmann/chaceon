// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 w3fld2md.F90:65-687, w3fld1md.F90 and w3srcemd.F90:2521-2543.
//! Reuse the source scratch layout of ww3-gpu's srce_fld2.hpp.
use crate::constants::{GRAV, PI, TPI};
use crate::fork_math::{atan2, tanh};
use crate::srce::{SrceParams, SrcePoint, SrceTables};
use ww3_libm::{expf, logf, powf, sincosf, sqrtf};

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Params {
    pub enabled: u32,
    pub nkt: u32,
    pub choice: i32,
    pub tail: [f32; 4],
    pub xfr: f32,
    pub facsd: f32,
    pub fttr: f32,
    pub thoff: f32,
}

fn sig2wn(sig: f32, depth: f32) -> f32 {
    let mut k = sig * sig / GRAV;
    if tanh(k * depth, 1) < 0.99 && k > 0. {
        loop {
            let h = tanh(k * depth, 1);
            let ex = ww3_libm::exp((k * depth) as f64);
            let c = ((ex + 1. / ex) * 0.5) as f32;
            let next = k - (GRAV * k * h - sig * sig) / (GRAV * h + GRAV * k * depth / (c * c));
            if (next - k).abs() / k < 0.0001 {
                return next;
            }
            k = next;
        }
    }
    k
}

fn wnd2z0m(u: f32) -> f32 {
    if u > 85. {
        return f32::from_bits(0x39b7eb8a);
    }
    let u2 = u * u;
    let u3 = u * u2;
    let u4 = u2 * u2;
    let u5 = u3 * u2;
    let u6 = u3 * u3;
    let z = if u <= 5. {
        let x = 7.59e-4 * u2 + 2.46e-2 * u;
        0.0185 / 9.8 * (x * x)
    } else if u < 10. {
        0.00000235 * (u2 - 25.) + 3.805129199617346e-05
    } else if u < 60. {
        -0.0010745704660847233 + 0.00044745137674732834 * u - 6.508676881906914e-05 * u2
            + 4.507055294438727e-06 * u3
            - 1.331896578363359e-07 * u4
            + 1.7398510865876079e-09 * u5
            - 8.367276172397277e-12 * u6
    } else {
        0.0406766967657759 - 0.0013914681964973246 * u
            + 7.107636825694182e-06 * u2
            + 1.7648562021709124e-07 * u3
            - 3.329705958751961e-10 * u4
            - 3.2260663894433345e-11 * u5
            + 2.1151080765239772e-13 * u6
    };
    let l = logf(10. / z);
    let tmp = 0.4 * 0.4 / (l * l);
    let a = if u < 20. {
        0.99
    } else if u < 45. {
        0.99 + (u - 20.) * (0.75 - 0.99) / 25.
    } else {
        0.75
    };
    10. / expf(sqrtf(0.4 * 0.4 / (tmp * a)))
}

fn wnd2sat(u: f32) -> f32 {
    let u2 = u * u;
    let s = if u < 20. {
        0.960758623686446e-3 * u - 0.022919753482426e-3 * u2 - 0.084461041915030e-3
    } else if u < 45. {
        0.000001058147954 * (u * u2) - 0.000000006585745 * (u2 * u2) - 0.000065829151883 * u2
            + 0.001587028483595 * u
            - 0.002857112191889
    } else {
        0.012706067280674 - 0.000178498197241 * u
    };
    s.max(0.002).min(0.014)
}

pub fn work_len(p: &SrceParams) -> usize {
    if p.fld2.enabled == 0 {
        return 0;
    }
    // An upper bound set by the grid writer, independent of the local depth.
    (p.fld2.nkt as usize) * (p.nth as usize + 4)
}

pub fn calc_fpi(
    p: &SrceParams,
    t: &SrceTables,
    s: &[f32],
    cg: &[f32],
    so: usize,
    ko: usize,
) -> f32 {
    let (nk, nth) = (p.nk as usize, p.nth as usize);
    let (mut m0, mut m1, mut band) = (0., 0., 0.);
    each!(k, 0, nk - 1, {
        let mut sum = 0.;
        each!(j, 0, nth - 1, {
            sum += s[so + k * nth + j].max(0.);
        });
        let x = t.sig[k + 1];
        band = sum * t.dden[k] / (cg[ko + k] * (x * x * x));
        m0 += band;
        m1 += band / x;
    });
    band /= t.dden[nk - 1];
    m0 += band * p.spr.fte;
    m1 += band * p.fld2.fttr;
    if m1 < 1e-20 {
        p.fld2.xfr * t.sig[nk]
    } else {
        m0 / m1
    }
}

#[allow(clippy::too_many_arguments)]
pub fn stress(
    p: &SrceParams,
    t: &SrceTables,
    pt: &SrcePoint,
    spec: &[f32],
    so: usize,
    depth: f32,
    fpi: f32,
    w: &mut [f32],
    o: usize,
) -> (f32, f32, f32) {
    let q = &p.fld2;
    let (nk, nth) = (p.nk as usize, p.nth as usize);
    let dth = p.sin.dth;
    let theta = |j: usize| dth * (q.thoff + j as f32);
    let (su, cu) = sincosf(pt.u10dir);
    let speed = pt.coef * pt.u10abs;
    let (x, y) = (speed * cu, speed * su);
    let u = sqrtf(x * x + y * y);
    let dir = atan2(y, x, 1);
    let (sn, cs) = sincosf(dir);
    let sat = if q.choice == 0 { q.tail[0] } else { wnd2sat(u) };
    let uk = u * 0.4;
    let bulk = uk / logf(p.spr.zzwnd / wnd2z0m(u));
    let x2 = q.xfr * q.xfr;
    let mut n = nk;
    let mut top = sig2wn(t.sig[nk], depth);
    while top < 366. && n < q.nkt as usize {
        n += 1;
        top *= x2;
    }
    let (sg, cp, dw, a) = (o + n, o + 2 * n, o + 3 * n, o + 4 * n);
    each!(k, 0, n - 1, {
        let sig = if k < nk {
            t.sig[k + 1]
        } else {
            w[sg + k - 1] * q.xfr
        };
        w[sg + k] = sig;
        w[o + k] = sig2wn(sig, depth);
        w[cp + k] = sig / w[o + k];
        each!(j, 0, nth - 1, {
            w[a + k * nth + j] = if k < nk {
                spec[so + k * nth + j] * sig
            } else {
                w[a + (nk - 1) * nth + j] * powf(w[o + nk - 1], 3.) / powf(w[o + k], 3.)
            };
        });
    });
    each!(k, 1, n - 2, {
        w[dw + k] = (w[o + k + 1] - w[o + k - 1]) * 0.5;
    });
    w[dw] = (w[o + 1] - w[o] / x2) * 0.5;
    w[dw + n - 1] = (x2 * w[o + n - 1] - w[o + n - 2]) * 0.5;
    let wa = sig2wn(fpi * TPI * q.tail[1], depth);
    let wb = sig2wn(fpi * TPI * q.tail[2], depth);
    let mut k1 = 1;
    while k1 + 1 < n - 6 && wa >= w[o + k1] {
        k1 += 1;
    }
    let mut k2 = k1 + 2;
    while k2 + 1 < n - 4 && wb >= w[o + k2] {
        k2 += 1;
    }
    let mut k3 = k2 + 2;
    while k3 + 1 < n - 2 && 2. * wb >= w[o + k3] {
        k3 += 1;
    }

    // APPENDTAIL. Average tied peak directions across the circular seam.
    let mut bt = 0.;
    let mut peak = 0_f32;
    let cube = powf(w[o + k1], 3.);
    each!(j, 0, nth - 1, {
        bt += w[a + k1 * nth + j] * cube * dth;
        peak = peak.max(w[a + k2 * nth + j]);
    });
    let slope = (sat - bt) / (w[o + k2] - w[o + k1]);
    let intercept = bt - slope * w[o + k1];
    let mut largest = 0_f32;
    each!(j, 0, nth - 1, {
        if peak == w[a + k2 * nth + j] {
            let mut angle = theta(j);
            if angle < 0. {
                angle += TPI;
            }
            largest = largest.max(angle);
        }
    });
    let (mut mean, mut count) = (0., 0.);
    each!(j, 0, nth - 1, {
        if peak == w[a + k2 * nth + j] {
            let mut angle = theta(j);
            if angle < 0. {
                angle += TPI;
            }
            if largest - angle > PI {
                angle += TPI;
            }
            mean += angle;
            count += 1.;
        }
    });
    mean /= count;
    if mean >= TPI {
        mean -= TPI;
    }
    let (s, c) = sincosf(dir - mean);
    let rotation = if c >= 0. {
        atan2(s, ww3_libm::sqrt(1. - s as f64 * s as f64) as f32, 1)
    } else {
        atan2(ww3_libm::sqrt(1. - c as f64 * c as f64) as f32, c, 1).copysign(s)
    };
    let turn = rotation / (w[o + k3] - w[o + k2]);
    each!(k, k1, n - 1, {
        let level = if k < k2 {
            slope * w[o + k] + intercept
        } else {
            sat
        };
        let angle = if k > k3 {
            dir
        } else {
            mean + turn * (w[o + k] - w[o + k2])
        };
        let mut total = 0.;
        each!(j, 0, nth - 1, {
            let i = a + k * nth + j;
            if k >= k2 {
                let cos = sincosf(theta(j) - angle).1.max(0.);
                w[i] = cos * cos;
            }
            total += w[i];
        });
        let avg = total / nth as f32;
        each!(j, 0, nth - 1, {
            let i = a + k * nth + j;
            let cube = crate::mvec::pow(w[o + k], 3., j as i32 + 1, p.nth, 1);
            w[i] = if avg != 0. {
                level * w[i] / TPI / cube / avg
            } else {
                0.
            };
        });
    });

    let mut guess = bulk;
    let u2 = u * u;
    let mut its = 1;
    loop {
        let z0 = 10. / expf(uk / guess);
        let (mut tx, mut ty) = (0., 0.);
        each!(k, 0, n - 1, {
            let wind = guess / 0.4 * logf((PI / w[o + k]).min(20.) / z0);
            let (mut ax, mut ay) = (0., 0.);
            each!(j, 0, nth - 1, {
                let proj = wind * sincosf(dir - theta(j)).1;
                let coef = if proj > w[cp + k] {
                    0.11
                } else if proj >= 0. {
                    0.01
                } else {
                    0.1
                };
                let v = proj - w[cp + k];
                let scin = coef * v * v.abs() * pt.dair / 1000. * w[o + k] / w[cp + k];
                let (st, ct) = sincosf(theta(j));
                let b = w[a + k * nth + j] * scin;
                ax += b * ct * w[sg + k] * dth;
                ay += b * st * w[sg + k] * dth;
            });
            tx += 1000. * w[dw + k] * ax;
            ty += 1000. * w[dw + k] * ay;
        });
        let cdf = sqrtf(ty * ty + tx * tx) / pt.dair / u2;
        let (mut z, mut smooth) = (0.001, 0.);
        each!(i, 1, 9, {
            let prev = z;
            smooth = uk / if i == 1 { 9.2103405 } else { logf(10. / prev) };
            z = (0.132 * (0.105 / 10000.)) / smooth;
            if (z / prev - 1.).abs() < 1e-4 {
                break;
            }
        });
        let mut cds = smooth * smooth / u2;
        cds = cds / 3. * (cds * 2. / (cdf + cds) + 1.);
        let visc = pt.dair * cds * u2;
        let (vx, vy) = (visc * cs, visc * sn);
        tx += vx;
        ty += vy;
        let ust = sqrtf(sqrtf(ty * ty + tx * tx) / pt.dair);
        let ratio = ((guess - ust) * 100. / ((ust + guess) * 0.5)).abs();
        its += 1;
        if ratio >= 0.01 && its < 20 {
            guess = (ust * 0.5) * 2.;
            continue;
        }
        let cd = ust * ust / u2;
        let charn = 0.01 / sqrtf(sqrtf(vx * vx + vy * vy) / (ust * ust));
        if !(cd < 0.01 && cd > 0.0005) || ratio >= 5. {
            return (bulk, dir, charn);
        }
        return (ust, atan2(ty, tx, 1), charn);
    }
}
