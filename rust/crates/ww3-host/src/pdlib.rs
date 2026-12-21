// SPDX-License-Identifier: MPL-2.0
//! Regional PDLIB at WW3@c0eacbc4.
use crate::moddef::ModDef;
use ww3_kernels::constants::{DERA, RADIUS};

/// Storage reused across all implicit steps of one grid.
pub struct Workspace {
    matrix: Vec<f32>,
    rhs: Vec<f32>,
    done: Vec<bool>,
    sum: Vec<f64>,
}

pub struct Domain {
    area: Vec<f32>,
    wet: Vec<u8>,
    pub depth: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    cad: Vec<f32>,
    offsets: Vec<i32>,
    columns: Vec<i32>,
    diagonal: Vec<i32>,
    cells: Vec<Cell>,
    directions: Vec<u8>,
}
struct Cell {
    nodes: [usize; 3],
    normal: [[f32; 2]; 3],
    third: f32,
    entries: [[usize; 3]; 3],
}
impl Domain {
    // PDLIB/yowpdlibmain.F90:1356-1417 and w3triamd.F90:2021-2156.
    pub fn new(m: &ModDef) -> Self {
        let mesh = m.mesh.as_ref().unwrap();
        // W3IOGR solver record (w3iogrmd.F90:797-820). Reject modes whose
        // matrix or convergence test differs from the ordered IMEM=1 path.
        let flags = |off: usize, len: usize| {
            mesh.solver[off..off + len * 4]
                .chunks_exact(4)
                .map(|a| i32::from_be_bytes(a.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        assert_eq!(flags(0, 6), [0, 0, 0, 0, 1, 0], "expected IMPTOTAL");
        assert_eq!(
            flags(28, 3),
            [1, 1, 1],
            "expected refraction, frequency shift and sources"
        );
        assert_eq!(
            flags(76, 6),
            [1, 1, 0, 0, 1, 1],
            "unsupported PDLIB solver flags"
        );
        assert_eq!(
            flags(128, 2),
            [0, 0],
            "unsupported levels or nonlinear source iteration"
        );
        assert!(m.flagll && m.flcx && m.flcy && m.flcth && m.flck && m.flsou);
        let n = m.nsea as usize;
        let nth = m.nth as usize;
        let nk = m.nk as usize;
        let ns = nth * nk;
        let depth: Vec<_> = m.zb.iter().map(|z| (-z).max(0.)).collect();
        let wet: Vec<_> = depth
            .iter()
            .map(|&d| (d as f64 >= m.dmin as f64 + 1e-5) as u8)
            .collect();
        let mut rows = vec![Vec::new(); n];
        for &t in &mesh.triangles {
            for i in t {
                rows[i].extend(t);
            }
        }
        let mut columns = Vec::new();
        let mut offsets = vec![0];
        let mut diagonal = vec![];
        for (i, r) in rows.iter_mut().enumerate() {
            r.sort_unstable();
            r.dedup();
            diagonal.push((columns.len() + r.binary_search(&i).unwrap() + 1) as i32);
            columns.extend(r.iter().map(|&j| j as i32 + 1));
            offsets.push(columns.len() as i32);
        }
        let mut area = vec![0.; n];
        let mut weight = vec![0.; n];
        let mut dx = vec![0.; n];
        let mut dy = vec![0.; n];
        let mut cells = Vec::new();
        let fact = 1. / (DERA * RADIUS);
        for &t in &mesh.triangles {
            let normal: [[f32; 2]; 3] = std::array::from_fn(|i| {
                let (a, b) = (t[(i + 1) % 3], t[(i + 2) % 3]);
                [-(m.ygrd[b] - m.ygrd[a]), m.xgrd[b] - m.xgrd[a]]
            });
            let a = (normal[1][1] * (-normal[2][0]) - (-normal[1][0]) * normal[2][1]) * 0.5;
            assert!(a >= f32::MIN_POSITIVE);
            let third = (a as f64 / 3.) as f32;
            let lat = (1. / 3.) * (m.clatis[t[0]] + m.clatis[t[1]] + m.clatis[t[2]]);
            let v = t.map(|i| depth[i] * fact);
            let dot = |j: usize| v[0] * normal[0][j] + v[1] * normal[1][j] + v[2] * normal[2][j];
            for i in t {
                area[i] += third;
                weight[i] += 2. * a;
                dx[i] += dot(0) * lat;
                dy[i] += dot(1);
            }
            let entries =
                t.map(|i| t.map(|j| offsets[i] as usize + rows[i].binary_search(&j).unwrap()));
            cells.push(Cell {
                nodes: t,
                normal,
                third,
                entries,
            });
        }
        let mut cg = vec![0.; n * (nk + 2)];
        let mut wn = cg.clone();
        let mut cad = vec![0.; n * ns];
        let f = 1. / m.dth;
        for i in 0..n {
            dx[i] /= weight[i];
            dy[i] /= weight[i];
            let h = depth[i].max(m.dmin);
            for k in 0..nk + 2 {
                let j = i * (nk + 2) + k;
                (wn[j], cg[j]) = ww3_kernels::pdlib::wavnu3(m.sig[k], h);
                if k == 0 || k > nk || wet[i] == 0 || mesh.status[i] != 1 {
                    continue;
                }
                // w3parall.F90:447-589, PROP_REFRACTION_PR3 without currents.
                let d = if h * wn[j] < 5. {
                    (cg[j] * wn[j] - 0.5 * m.sig[k]).max(0.) / h
                } else {
                    0.
                };
                let frk = f * d / wn[j];
                let frg = f * m.cthg0s[i] * cg[j];
                for l in 0..nth {
                    let s = (k - 1) * nth + l;
                    cad[i * ns + s] =
                        0. + frg * m.ecos[s] + frk * (m.esin[s] * dx[i] - m.ecos[s] * dy[i]);
                }
            }
        }
        Self {
            area,
            wet,
            depth,
            cg,
            wn,
            cad,
            columns,
            diagonal,
            offsets,
            cells,
            directions: mesh.directions.clone(),
        }
    }
}

impl Domain {
    // calcARRAY_JACOBI_VEC, w3profsmd_pdlib.F90:3531-3787.
    // Iterate elements in their original order for each row's additions.
    fn transport(&self, m: &ModDef, dt: f32, va: &[f32], matrix: &mut [f32], rhs: &mut [f32]) {
        let nth = m.nth as usize;
        let nk = m.nk as usize;
        let ns = nth * nk;
        let status = &m.mesh.as_ref().unwrap().status;
        let fac = 1. / (DERA * RADIUS);
        let sixth = 1_f32 / 6.;
        for cell in &self.cells {
            let t = cell.nodes;
            let normal = cell.normal;
            for s in 0..ns {
                let k = s / nth + 1;
                let j = s % nth;
                let c = fac * m.ecos[j];
                let h = fac * m.esin[j];
                let v = t.map(|i| {
                    let cg = self.cg[i * (nk + 2) + k];
                    [c * cg / m.clats[i], h * cg]
                });
                let flux =
                    |i: usize, l: usize| (v[l][0] * normal[i][0] + v[l][1] * normal[i][1]) as f64;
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
                let delta: [f32; 3] =
                    std::array::from_fn(|i| ((cr[i] - kp[i]) as f64 / den as f64) as f32);
                for i in 0..3 {
                    let ip = t[i];
                    let p = ip * ns + s;
                    let diag = cell.entries[i][i] * ns + s;
                    if self.wet[ip] == 0 {
                        matrix[diag] += cell.third;
                        rhs[p] = 0.;
                        continue;
                    }
                    let ib = self.directions[ip * nth + j] as f32;
                    let dtk = kp[i] * dt * if status[ip] == 2 { 0. } else { ib };
                    rhs[p] += cell.third * va[p] * ib;
                    matrix[diag] = matrix[diag] + cell.third + dtk - dtk * delta[i];
                    for l in [(i + 1) % 3, (i + 2) % 3] {
                        matrix[cell.entries[i][l] * ns + s] -= dtk * delta[l];
                    }
                }
            }
        }
    }
    fn refract(&self, dt: f32, matrix: &mut [f32]) {
        let ns = self.cad.len() / self.area.len();
        for (ip, &diag) in self.diagonal.iter().enumerate() {
            for k in 0..ns {
                let c = self.cad[ip * ns + k];
                matrix[(diag as usize - 1) * ns + k] +=
                    (dt * c.max(0.) - dt * c.min(0.)) * self.area[ip];
            }
        }
    }
}

impl Domain {
    // w3srcemd.F90:1600-1662. Under ST0 the direct term is zero. DB1 and
    // TR1 each enter the implicit equation separately, in that order.
    fn sources(&self, m: &ModDef, dt: f32, va: &[f32], matrix: &mut [f32], rhs: &mut [f32]) {
        use ww3_kernels::{
            spr1::{Spr1Params, w3spr1},
            srce::{SrceParams, w3sdb1},
            str1::w3str1,
        };
        let (nk, nth) = (m.nk as usize, m.nth as usize);
        let ns = nk * nth;
        let p = SrceParams {
            nk: m.nk,
            nth: m.nth,
            nspec: ns as i32,
            sdbc1: m.sdbc1,
            sdbc2: m.sdbc2,
            fdonly: m.fdonly as u32,
            spr: ww3_kernels::sin4::Spr4Params {
                fte: m.fte,
                ftf: m.ftf,
                ..Default::default()
            },
            ..Default::default()
        };
        let mean = Spr1Params {
            nk: m.nk,
            nth: m.nth,
            fte: m.fte,
            ftf: m.ftf,
            ftwn: m.ftwn,
        };
        let empty = crate::insnl1::Snl1Tables {
            params: Default::default(),
            af11: vec![],
            pm: vec![],
            ic: vec![],
        };
        let t = m.tables(&empty);
        let mut work = vec![0.; 3 * ns + 2 * nk];
        let mut db = vec![0.; ns];
        let mut dd = db.clone();
        matrix.fill(0.);
        rhs.fill(0.);
        for ip in 0..self.area.len() {
            if self.wet[ip] == 0 || m.mesh.as_ref().unwrap().status[ip] != 1 {
                continue;
            }
            let o = ip * ns;
            let j = ip * (nk + 2) + 1;
            let a = &va[o..o + ns];
            let cg = &self.cg[j..j + nk];
            let wn = &self.wn[j..j + nk];
            let avg = w3spr1(&mean, &m.sig, &m.dden, a, cg, wn, &mut work, 0, 0, 0);
            w3str1(&p, &t, a, cg, wn, self.depth[ip], 0, 0, &mut work, 0);
            db.fill(0.);
            dd.fill(0.);
            w3sdb1(
                &p,
                a,
                self.depth[ip],
                avg.emean,
                avg.fmean,
                avg.wnmean,
                &mut db,
                &mut dd,
                0,
            );
            let sidt = self.area[ip] * dt;
            let diag = (self.diagonal[ip] as usize - 1) * ns;
            for s in 0..ns {
                let jac = m.clats[ip] / cg[s / nth];
                for (v, d) in [(db[s] * jac, dd[s].min(0.)), (work[s] * jac, work[ns + s])] {
                    let (v, d) = if v > 0. { (2. * v, -d) } else { (-v, 2. * d) };
                    rhs[o + s] += sidt * v;
                    matrix[diag + s] -= sidt * d;
                }
            }
        }
    }
}

impl Domain {
    pub fn workspace(&self) -> Workspace {
        let n = self.area.len();
        let ns = self.cad.len() / n;
        Workspace {
            matrix: vec![0.; ns * self.columns.len()],
            rhs: vec![0.; ns * n],
            done: vec![false; n],
            sum: vec![0.; ns],
        }
    }

    pub fn step(&self, m: &ModDef, dt: f32, va: &mut [f32], work: &mut Workspace) -> usize {
        self.step_with(m, dt, va, work, &mut ())
    }
    pub fn step_with(
        &self,
        m: &ModDef,
        dt: f32,
        va: &mut [f32],
        work: &mut Workspace,
        backend: &mut dyn Solver,
    ) -> usize {
        let nth = m.nth as usize;
        let nk = m.nk as usize;
        let ns = nth * nk;
        let mesh = m.mesh.as_ref().unwrap();
        let b = &mesh.solver;
        let int = |i: usize| i32::from_be_bytes(b[i..i + 4].try_into().unwrap());
        let dbl = |i: usize| f64::from_be_bytes(b[i..i + 8].try_into().unwrap());
        let stop = Stop {
            max_iter: int(100) as usize,
            percent: dbl(104),
            difference: dbl(112),
        };
        let Workspace {
            matrix: mat,
            rhs,
            done,
            sum,
        } = work;
        assert_eq!(va.len(), rhs.len());
        self.sources(m, dt, va, mat, rhs);
        for (i, v) in va.iter_mut().enumerate() {
            let ip = i / ns;
            *v = *v / self.cg[ip * (nk + 2) + 1 + i % ns / nth] * m.clats[ip];
        }
        self.transport(m, dt, va, mat, rhs);
        self.refract(dt, mat);
        let sys = System {
            nth,
            dt,
            area: &self.area,
            wet: &self.wet,
            directions: &self.directions,
            offsets: &self.offsets,
            columns: &self.columns,
            diagonal: &self.diagonal,
            matrix: mat,
            rhs,
            cad: &self.cad,
        };
        let iter = backend.solve(&sys, va, done, sum, &stop);
        for (i, v) in va.iter_mut().enumerate() {
            let ip = i / ns;
            *v = (self.cg[ip * (nk + 2) + 1 + i % ns / nth] / m.clats[ip] * *v).max(0.);
        }
        iter
    }
}

use ww3_kernels::pdlib::{Stop, System};
pub trait Halo: ww3_kernels::pdlib::Exchange {
    fn outgoing(&self) -> &[usize];
    fn incoming(&self) -> &[usize];
}
pub trait Solver {
    fn writer(&self) -> bool {
        true
    }
    fn solve(
        &mut self,
        sys: &System,
        va: &mut [f32],
        done: &mut [bool],
        sum: &mut [f64],
        stop: &Stop,
    ) -> usize {
        self.partition(sys, va, done, sum, stop, None)
    }
    fn partition(
        &mut self,
        sys: &System,
        va: &mut [f32],
        done: &mut [bool],
        sum: &mut [f64],
        stop: &Stop,
        halo: Option<&mut dyn Halo>,
    ) -> usize {
        match halo {
            None => sys.solve(va, done, sum, stop),
            Some(h) => sys.solve_partition(va, done, sum, stop, h),
        }
    }
}
impl Solver for () {}
