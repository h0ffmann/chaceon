// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 model/src/w3profsmd_pdlib.F90:5802-6268.
//! Single-partition IMEM=1 Jacobi with ordered block Gauss-Seidel updates.
//! Arrays omit the dummy VA column. CSR offsets start at zero, indices at one.

pub struct System<'a> {
    pub nth: usize,
    pub dt: f32,
    pub area: &'a [f32],
    pub wet: &'a [u8],
    pub directions: &'a [u8],
    pub offsets: &'a [i32],
    pub columns: &'a [i32],
    pub diagonal: &'a [i32],
    pub matrix: &'a [f32],
    pub rhs: &'a [f32],
    pub cad: &'a [f32],
}

pub struct Stop {
    pub max_iter: usize,
    pub difference: f64,
    pub percent: f64,
}

impl System<'_> {
    /// Steady depth, no current. Each node sees earlier nodes' new spectra.
    /// The scratch vector holds a complete block until all directions are read.
    pub fn solve(&self, va: &mut [f32], done: &mut [bool], sum: &mut [f64], stop: &Stop) -> usize {
        let n = self.area.len();
        let ns = sum.len();
        let nth = self.nth;
        done.fill(false);
        let mut iter = 0;
        loop {
            let mut converged = 0;
            for ip in 0..n {
                if self.wet[ip] == 0 || done[ip] {
                    converged += 1;
                    continue;
                }
                let p = ip * ns;
                let diag = (self.diagonal[ip] as usize - 1) * ns;
                for k in 0..ns {
                    sum[k] = self.rhs[p + k] as f64;
                }
                for j in self.offsets[ip] as usize..self.offsets[ip + 1] as usize {
                    let jp = self.columns[j] as usize - 1;
                    if jp != ip {
                        for k in 0..ns {
                            // eProd holds the rounded REAL product in double precision.
                            sum[k] -= (self.matrix[j * ns + k] * va[jp * ns + k]) as f64;
                        }
                    }
                }
                let scale = self.dt as f64 * self.area[ip] as f64;
                for k in 0..ns {
                    let prev = p + if k % nth == 0 { k + nth - 1 } else { k - 1 };
                    let next = p + if k % nth == nth - 1 {
                        k + 1 - nth
                    } else {
                        k + 1
                    };
                    sum[k] -= -scale * (self.cad[prev] as f64).max(0.) * va[prev] as f64;
                    sum[k] -= scale * (self.cad[next] as f64).min(0.) * va[next] as f64;
                }
                let (mut total, mut diff) = (0., 0.);
                for k in 0..ns {
                    let new = (sum[k] / self.matrix[diag + k] as f64) as f32;
                    total += new as f64;
                    diff += va[p + k] as f64 - new as f64;
                    va[p + k] = new;
                }
                let change = if total > 0. { diff.abs() / total } else { 0. };
                if iter > 1 && change < stop.difference {
                    done[ip] = true;
                    converged += 1;
                }
            }
            if iter > stop.max_iter
                || (iter % 10 == 0
                    && (n - converged) as f64 / n as f64 * 100.
                        <= stop.percent + f32::MIN_POSITIVE as f64)
            {
                break;
            }
            iter += 1;
        }
        for ip in 0..n {
            for k in 0..ns {
                let v = &mut va[ip * ns + k];
                *v = v.max(0.) * self.wet[ip] as f32 * self.directions[ip * nth + k % nth] as f32;
            }
        }
        iter
    }
}

// WAVNU3, w3dispmd.F90:405-454.
pub fn wavnu3(si: f32, h: f32) -> (f32, f32) {
    use crate::constants::{GRAV, PI};
    use ww3_libm::{expf, powf, sqrtf};
    let zpi = 2. * PI;
    let tp = si / zpi;
    let kh0 = zpi * zpi * h / GRAV * tp * tp;
    let tmp = 1.55 + 1.3 * kh0 + 0.216 * kh0 * kh0;
    let kh = kh0 * (1. + powf(kh0, 1.09) / expf(tmp.min(20.)))
        / sqrtf(crate::fork_math::tanh(kh0.min(20.), 1));
    let k = kh / h;
    let x = (2. * kh).min(20.) as f64;
    let sinh = ((ww3_libm::exp(x) - ww3_libm::exp(-x)) * 0.5) as f32;
    let cg = 0.5 * (1. + 2. * kh / sinh) * si / k;
    (k, cg)
}
