// SPDX-License-Identifier: MPL-2.0
//! WW3@5123f40d model/src/w3iogomd.F90:4622-4863,4883-5054.
//! The fork adds these output fields to group 8. MetOcean has no corresponding fields.
use crate::moddef::ModDef;
use ww3_kernels::constants::{GRAV, TPI, TPIINV};

const EPS: f32 = 1.0e-8_f32;
fn coupling(x: [f32; 3], dot: [f32; 3], omega: [f32; 3], plus: bool) -> f32 {
    let [ri, rj, rk] = x.map(|x| x.abs() + EPS);
    let [oi, oj, ok] = omega.map(|w| w + EPS);
    let [ij, ik, jk] = dot;
    let a = (oi * oj * rk / (ok * ri * rj)).sqrt();
    let b = (oi * ok * rj / (oj * ri * rk)).sqrt();
    let c = (oj * ok * ri / (oi * rj * rk)).sqrt();
    let (u, v) = if plus {
        (ij + ri * rj, ik + ri * rk)
    } else {
        (ij - ri * rj, ik - ri * rk)
    };
    0.0281349 * (u * a + v * b + (jk + rj * rk) * c)
}

fn secondhh(x: f32, y: f32, m: &ModDef, i: usize, j: usize) -> [f32; 4] {
    let d = x * y * (m.th[i] - m.th[j]).cos();
    let (a, b) = ((GRAV * x).sqrt(), (GRAV * y).sqrt());
    let f = (x / (2. * a)).sqrt() * (y / (2. * b)).sqrt();
    let z = (x * x + y * y + 2. * d + EPS).sqrt();
    let c = (GRAV * z).sqrt();
    let (u, v) = (x * x + d, d + y * y);
    let vm = TPI * coupling([z, x, y], [u, v, d], [c, a, b], false);
    let vp = TPI * coupling([-z, x, y], [-u, -v, d], [c, a, b], true);
    let fac = -(z / (2. * c)).sqrt() / f * (vm / (c - a - b + EPS) + vp / (c + a + b + EPS));
    let z = (x * x + y * y - 2. * d + EPS).sqrt();
    let c = (GRAV * z).sqrt() + EPS;
    let (u, v) = (x * x - d, d - y * y);
    let vm = TPI * coupling([x, z, y], [u, d, v], [a, c, b], false);
    let vp = TPI * coupling([y, -z, x], [-v, d, -u], [b, c, a], false);
    let diff = -(z.abs() / (2. * c)).sqrt() / f * (vm / (c + b - a + EPS) + vp / (c + a - b + EPS));
    let (sum, delta) = (fac + diff, diff - fac);
    let (ci, cj, si, sj) = (m.ecos[i], m.ecos[j], m.esin[i], m.esin[j]);
    let slope = |p: f32, q: f32| (x * x * (p * p) + y * y * (q * q)) * sum - x * y * p * q * delta;
    [
        sum,
        slope(ci, cj),
        slope(si, sj),
        (x * x * si * ci + y * y * sj * cj) * sum - x * y * ci * sj * delta,
    ]
}

pub struct Skewness {
    sig: Vec<f32>,
    df: Vec<f32>,
    wave: Vec<f32>,
    fac: Vec<[f32; 4]>,
}
impl Skewness {
    pub fn new(m: &ModDef) -> Self {
        let n = m.nk as usize + 13;
        let nt = m.nth as usize;
        let mut sig = vec![m.sig[1]; n];
        for i in 1..n {
            sig[i] = m.xfr * sig[i - 1];
        }
        let wave: Vec<_> = sig.iter().map(|s| s * s / GRAV).collect();
        let co = 0.5 * (m.xfr - 1.) * m.dth * TPIINV;
        let mut df = vec![co * sig[0]; n];
        for i in 1..n - 1 {
            df[i] = co * (sig[i] + sig[i - 1]);
        }
        df[n - 1] = co * sig[n - 2];
        // Store factors in the order SKEWNESS consumes them.
        let mut fac = Vec::with_capacity(n * n * nt * nt);
        for &x in &wave {
            for &y in &wave {
                for i in 0..nt {
                    for j in 0..nt {
                        fac.push(secondhh(x, y, m, i, j));
                    }
                }
            }
        }
        Self { sig, df, wave, fac }
    }

    pub fn update(&self, m: &ModDef, a: &[f32], cg: &[f32], out: &mut [f32; 3]) {
        let (nk, nt, n) = (m.nk as usize, m.nth as usize, self.sig.len());
        let mut f = vec![0.; nt * n];
        for k in 0..nt {
            for i in 0..nk {
                f[i * nt + k] = a[i * nt + k] / (TPIINV / m.sig[i + 1] * cg[i + 1]);
            }
        }
        for i in nk..n {
            let r = self.sig[nk - 1] / self.sig[i];
            let fh = ((r * r) * r) * (r * r);
            for k in 0..nt {
                f[i * nt + k] = f[(nk - 1) * nt + k] * fh;
            }
        }
        let mut mu = [0.; 4];
        let mut fac = self.fac.iter();
        for i in 0..n {
            for j in 0..n {
                for k in 0..nt {
                    for l in 0..nt {
                        let d = self.df[i] * self.df[j] * f[i * nt + k] * f[j * nt + l];
                        let w = fac.next().unwrap();
                        mu[0] += 3. * w[0] * d;
                        for q in 1..4 {
                            mu[q] += w[q] * d;
                        }
                    }
                }
            }
        }
        let (mut e, mut x, mut y, mut xy) = (0., 0., 0., 0.);
        for k in 0..nt {
            for i in 0..n {
                let w = self.wave[i] * self.wave[i];
                let d = self.df[i] * f[i * nt + k];
                let (c, s) = (m.ecos[k], m.esin[k]);
                e += d;
                x += w * (c * c) * d;
                y += w * (s * s) * d;
                xy += w * c * s * d;
            }
        }
        // The reference retains the previous values below the energy threshold.
        if e > 1e-7 {
            let norm = |v: f32, i: f32, j: f32, k: f32| {
                // The fork calls powf even for exponent 0.5 (SKEWNESS, w3iogomd.F90:5027).
                let d = ww3_libm::powf(e, i) * ww3_libm::powf(x, j) * ww3_libm::powf(y, k);
                if d != 0. { v / d } else { 0. }
            };
            let skew = norm(mu[0], 1.5, 0., 0.);
            let cross = norm(xy, 0., 0.5, 0.5);
            let delta = (norm(mu[1], 0.5, 1., 0.) + norm(mu[2], 0.5, 0., 1.)
                - 2. * cross * norm(mu[3], 0.5, 0.5, 0.5))
                / (1. - cross * cross);
            *out = [skew, -0.125 * delta, -0.125 * skew / 3.];
        }
    }
}
