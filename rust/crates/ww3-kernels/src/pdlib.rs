// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 model/src/w3profsmd_pdlib.F90:5802-6268.
//! IMEM=1 Jacobi with ordered block Gauss-Seidel updates.
//! Arrays omit the dummy VA column. CSR offsets start at zero, indices at one.

/// IMPTOTAL changes units before transport and restores them after masking.
/// Preserve the two distinct division orders on both CPU and CUDA.
#[inline]
pub fn to_transport(va: f32, cg: f32, clat: f32) -> f32 {
    va / cg * clat
}

#[inline]
pub fn to_action(value: f32, cg: f32, clat: f32) -> f32 {
    (cg / clat * value).max(0.)
}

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
    pub metocean: bool,
    pub max_iter: usize,
    pub difference: f64,
    pub percent: f64,
}

pub trait Exchange {
    fn owns(&self, _: usize) -> bool {
        true
    }
    fn sync(&mut self, _: &mut [f32]) {}
    fn count(&self, n: usize) -> usize {
        n
    }
}
impl Exchange for () {}
impl System<'_> {
    /// Steady depth, no current. Each node sees earlier nodes' new spectra.
    /// The scratch vector holds a complete block until all directions are read.
    pub fn solve(&self, va: &mut [f32], done: &mut [bool], sum: &mut [f64], stop: &Stop) -> usize {
        self.solve_partition(va, done, sum, stop, &mut ())
    }
    pub fn solve_partition(
        &self,
        va: &mut [f32],
        done: &mut [bool],
        sum: &mut [f64],
        stop: &Stop,
        exchange: &mut (impl Exchange + ?Sized),
    ) -> usize {
        let n = self.area.len();
        let ns = sum.len();
        let nth = self.nth;
        done.fill(false);
        let mut iter = 0;
        loop {
            let mut converged = 0;
            for ip in 0..n {
                if !exchange.owns(ip) {
                    continue;
                }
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
                    let quotient = sum[k] / self.matrix[diag + k] as f64;
                    let new = quotient as f32;
                    let comparison = if stop.metocean { quotient } else { new as f64 };
                    total += comparison;
                    diff += va[p + k] as f64 - comparison;
                    va[p + k] = new;
                }
                let change = if total > 0. { diff.abs() / total } else { 0. };
                if iter > 1 && change < stop.difference {
                    done[ip] = true;
                    converged += 1;
                }
            }
            exchange.sync(va);
            if iter > stop.max_iter
                || (iter % 10 == 0
                    && (n - exchange.count(converged)) as f64 / n as f64 * 100.
                        <= stop.percent + f32::MIN_POSITIVE as f64)
            {
                break;
            }
            iter += 1;
        }
        self.mask(va);
        iter
    }
    pub fn mask(&self, va: &mut [f32]) {
        let n = self.area.len();
        let ns = va.len() / n;
        let nth = self.nth;
        for ip in 0..n {
            for k in 0..ns {
                let v = &mut va[ip * ns + k];
                *v = v.max(0.) * self.wet[ip] as f32 * self.directions[ip * nth + k % nth] as f32;
            }
        }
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

/// One block owns a partition. All reads of a node's angular neighbors
/// complete before any of its values change. Lane zero sums in WW3 order.
/// # Safety
/// All lanes in a block must call with the same buffers and a block barrier.
/// config has seven words (n, ns, nth, max_iter, dt bits, sweep, MetOcean flag), limits has
/// two doubles. CSR offsets have n+1 entries, columns and matrix have one
/// index and ns values per entry. Each node has ns values in va, rhs and
/// cad, nth directions and one area, wet, diagonal and done value. Scratch
/// next holds ns doubles. result is a single shared word.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub unsafe fn solve_block(
    config: *const u32,
    limits: *const f64,
    area: *const f32,
    wet: *const u8,
    directions: *const u8,
    offsets: *const i32,
    columns: *const i32,
    diagonal: *const i32,
    matrix: *const f32,
    rhs: *const f32,
    cad: *const f32,
    va: *mut f32,
    done: *mut u32,
    next: *mut f64,
    result: *mut u32,
    lane: usize,
    stride: usize,
    barrier: impl Fn(),
) {
    unsafe {
        let n = *config as usize;
        let ns = *config.add(1) as usize;
        let nth = *config.add(2) as usize;
        let max_iter = *config.add(3);
        let dt = f32::from_bits(*config.add(4)) as f64;
        // Zero runs the complete partition locally. MPI ranks launch one
        // sweep at a time and exchange only interface columns between launches.
        let sweep = *config.add(5);
        let metocean = *config.add(6) != 0;
        let mut i = lane;
        while sweep <= 1 && i < n {
            done.add(i).write_volatile((*wet.add(i) == 0) as u32);
            i += stride;
        }
        barrier();
        let mut iter = if sweep == 0 { 0 } else { sweep - 1 };
        loop {
            let mut ip = 0;
            while ip < n {
                if done.add(ip).read_volatile() == 0 {
                    let p = ip * ns;
                    let diag = (*diagonal.add(ip) as usize - 1) * ns;
                    let scale = dt * *area.add(ip) as f64;
                    let mut k = lane;
                    while k < ns {
                        let mut sum = *rhs.add(p + k) as f64;
                        let mut j = *offsets.add(ip) as usize;
                        while j < *offsets.add(ip + 1) as usize {
                            let jp = *columns.add(j) as usize - 1;
                            if jp != ip {
                                sum -= (*matrix.add(j * ns + k)
                                    * va.add(jp * ns + k).read_volatile())
                                    as f64;
                            }
                            j += 1;
                        }
                        let prev = p + if k % nth == 0 { k + nth - 1 } else { k - 1 };
                        let after = p + if k % nth == nth - 1 {
                            k + 1 - nth
                        } else {
                            k + 1
                        };
                        sum -= -scale
                            * (*cad.add(prev) as f64).max(0.)
                            * va.add(prev).read_volatile() as f64;
                        sum -= scale
                            * (*cad.add(after) as f64).min(0.)
                            * va.add(after).read_volatile() as f64;
                        let quotient = sum / *matrix.add(diag + k) as f64;
                        next.add(k).write_volatile(if metocean {
                            quotient
                        } else {
                            quotient as f32 as f64
                        });
                        k += stride;
                    }
                    barrier();
                    if lane == 0 && iter > 1 {
                        let (mut total, mut diff) = (0f64, 0f64);
                        let mut k = 0;
                        while k < ns {
                            let new = next.add(k).read_volatile();
                            total += new;
                            diff += va.add(p + k).read_volatile() as f64 - new;
                            k += 1;
                        }
                        let change = if total > 0. { diff.abs() / total } else { 0. };
                        done.add(ip).write_volatile((change < *limits) as u32);
                    }
                    barrier();
                    k = lane;
                    while k < ns {
                        va.add(p + k)
                            .write_volatile(next.add(k).read_volatile() as f32);
                        k += stride;
                    }
                    barrier();
                }
                ip += 1;
            }
            if sweep != 0 && lane != 0 {
                return;
            }
            if lane == 0 {
                let mut stop = iter > max_iter;
                if sweep == 0 && iter % 10 == 0 {
                    let mut converged = 0;
                    let mut i = 0;
                    while i < n {
                        converged += done.add(i).read_volatile() as usize;
                        i += 1;
                    }
                    stop |= (n - converged) as f64 / n as f64 * 100.
                        <= *limits.add(1) + f32::MIN_POSITIVE as f64;
                }
                if sweep != 0 {
                    if iter % 10 == 0 {
                        let mut remaining = 0;
                        let mut i = 0;
                        while i < n {
                            remaining += (done.add(i).read_volatile() == 0) as u32;
                            i += 1;
                        }
                        result.write_volatile(remaining);
                    }
                    return;
                }
                result.write_volatile(if stop { iter + 1 } else { 0 });
            }
            barrier();
            let stop = result.read_volatile() != 0;
            barrier();
            if stop {
                break;
            }
            iter += 1;
        }
        let mut j = lane;
        while j < n * ns {
            let ip = j / ns;
            let value = va.add(j).read_volatile().max(0.)
                * *wet.add(ip) as f32
                * *directions.add(ip * nth + j % nth) as f32;
            va.add(j).write_volatile(value);
            j += stride;
        }
    }
}

#[repr(C)]
pub struct Cell {
    pub nodes: [usize; 3],
    pub normal: [[f32; 2]; 3],
    pub third: f32,
    pub reserved: u32,
    pub entries: [[usize; 3]; 3],
}

/// Per-element transport coefficients for one spectral bin.
/// WW3@c0eacbc4 model/src/w3profsmd_pdlib.F90:3531-3787.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn transport_coefficients(
    cell: &Cell,
    s: usize,
    nth: usize,
    nk: usize,
    cg: &[f32],
    clats: &[f32],
    ecos: &[f32],
    esin: &[f32],
) -> ([f32; 3], [f32; 3]) {
    use crate::constants::{DERA, RADIUS};
    let t = cell.nodes;
    let normal = cell.normal;
    let fac = 1. / (DERA * RADIUS);
    let sixth = 1_f32 / 6.;
    let k = s / nth + 1;
    let j = s % nth;
    let c = fac * ecos[j];
    let h = fac * esin[j];
    let v = t.map(|i| {
        let cg = cg[i * (nk + 2) + k];
        [c * cg / clats[i], h * cg]
    });
    let flux = |i: usize, l: usize| (v[l][0] * normal[i][0] + v[l][1] * normal[i][1]) as f64;
    let (a, b, d, e, g, h) = (
        flux(0, 1),
        flux(0, 2),
        flux(1, 2),
        flux(1, 0),
        flux(2, 0),
        flux(2, 1),
    );
    let cr = [
        2. * g + h + d + 2. * e,
        2. * h + 2. * a + b + g,
        2. * b + 2. * d + e + a,
    ]
    .map(|x| (-(sixth as f64) * x) as f32);
    let l = |q: usize| sixth * (v[0][q] + v[1][q] + v[2][q]);
    let k = normal.map(|r| l(0) * r[0] + l(1) * r[1]);
    let den = (k[0].min(0.) + k[1].min(0.) + k[2].min(0.)).min(-f32::MIN_POSITIVE);
    let kp = k.map(|x| x.max(0.));
    let delta: [f32; 3] = core::array::from_fn(|i| ((cr[i] - kp[i]) as f64 / den as f64) as f32);
    (kp, delta)
}

/// Parameters for the static-depth ST0 DB1 TR1 implicit source contribution.
#[repr(C)]
pub struct SourceParams {
    pub nk: i32,
    pub nth: i32,
    pub sdbc1: f32,
    pub sdbc2: f32,
    pub fdonly: u32,
    pub fte: f32,
    pub ftf: f32,
    pub ftwn: f32,
}

/// Assemble DB1 and TR1, in that order, for one node.
#[allow(clippy::too_many_arguments)]
pub fn source_node(
    p: &SourceParams,
    sig: &[f32],
    dden: &[f32],
    a: &[f32],
    cg: &[f32],
    wn: &[f32],
    depth: f32,
    sidt: f32,
    clat: f32,
    scratch: &mut [f32],
    diag: &mut [f32],
    rhs: &mut [f32],
) {
    use crate::{
        spr1::{Spr1Params, w3spr1},
        srce::{SrceParams, SrceTables, w3sdb1},
        str1::w3str1,
    };
    let ns = (p.nk * p.nth) as usize;
    let params = SrceParams {
        nk: p.nk,
        nth: p.nth,
        nspec: ns as i32,
        sdbc1: p.sdbc1,
        sdbc2: p.sdbc2,
        fdonly: p.fdonly,
        spr: crate::sin4::Spr4Params {
            fte: p.fte,
            ftf: p.ftf,
            ..Default::default()
        },
        ..Default::default()
    };
    let mean = Spr1Params {
        nk: p.nk,
        nth: p.nth,
        fte: p.fte,
        ftf: p.ftf,
        ftwn: p.ftwn,
    };
    let tables = SrceTables {
        sig,
        dden,
        ..Default::default()
    };
    let (db, scratch) = scratch.split_at_mut(ns);
    let (dd, work) = scratch.split_at_mut(ns);
    let avg = w3spr1(&mean, sig, dden, a, cg, wn, work, 0, 0, 0);
    w3str1(&params, &tables, a, cg, wn, depth, 0, 0, work, 0);
    db.fill(0.);
    dd.fill(0.);
    w3sdb1(
        &params, a, depth, avg.emean, avg.fmean, avg.wnmean, db, dd, 0,
    );
    for s in 0..ns {
        let jac = clat / cg[s / p.nth as usize];
        for (v, d) in [(db[s] * jac, dd[s].min(0.)), (work[s] * jac, work[ns + s])] {
            let (v, d) = if v > 0. { (2. * v, -d) } else { (-v, 2. * d) };
            rhs[s] += sidt * v;
            diag[s] -= sidt * d;
        }
    }
}
