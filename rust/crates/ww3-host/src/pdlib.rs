// SPDX-License-Identifier: MPL-2.0
//! Regional PDLIB at WW3@c0eacbc4.
use crate::moddef::ModDef;
use ww3_kernels::constants::{DERA, RADIUS};
use ww3_kernels::pdlib::{Cell, transport_coefficients};

/// Storage reused across all implicit steps of one grid.
pub struct Workspace {
    matrix: Vec<f32>,
    rhs: Vec<f32>,
    done: Vec<bool>,
    sum: Vec<f64>,
}

pub struct Domain {
    pub area: Vec<f32>,
    pub wet: Vec<u8>,
    pub depth: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub cad: Vec<f32>,
    offsets: Vec<i32>,
    columns: Vec<i32>,
    pub diagonal: Vec<i32>,
    pub cells: Vec<Cell>,
    pub directions: Vec<u8>,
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
                reserved: 0,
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
    pub fn status<'a>(m: &'a ModDef) -> &'a [i16] {
        &m.mesh.as_ref().unwrap().status
    }
    // calcARRAY_JACOBI_VEC, w3profsmd_pdlib.F90:3531-3787.
    // Iterate elements in their original order for each row's additions.
    fn transport(&self, m: &ModDef, dt: f32, va: &[f32], matrix: &mut [f32], rhs: &mut [f32]) {
        let nth = m.nth as usize;
        let nk = m.nk as usize;
        let ns = nth * nk;
        let status = &m.mesh.as_ref().unwrap().status;
        for cell in &self.cells {
            let t = cell.nodes;
            for s in 0..ns {
                let j = s % nth;
                let (kp, delta) =
                    transport_coefficients(cell, s, nth, nk, &self.cg, &m.clats, &m.ecos, &m.esin);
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
        let (nk, nth) = (m.nk as usize, m.nth as usize);
        let ns = nk * nth;
        let params = source_params(m);
        let mut scratch = vec![0.; 5 * ns + 2 * nk];
        matrix.fill(0.);
        rhs.fill(0.);
        for ip in 0..self.area.len() {
            // MetOcean w3wavemd.F90:1483-1540 calls W3SRCE for each
            // owned node. Keep the fork's separate mesh-status gate.
            if self.wet[ip] == 0 || (m.is_ww3_gpu() && Self::status(m)[ip] != 1) {
                continue;
            }
            let o = ip * ns;
            let j = ip * (nk + 2) + 1;
            let a = &va[o..o + ns];
            let cg = &self.cg[j..j + nk];
            let wn = &self.wn[j..j + nk];
            let diag = (self.diagonal[ip] as usize - 1) * ns;
            ww3_kernels::pdlib::source_node(
                &params,
                &m.sig,
                &m.dden,
                a,
                cg,
                wn,
                self.depth[ip],
                self.area[ip] * dt,
                m.clats[ip],
                &mut scratch,
                &mut matrix[diag..diag + ns],
                &mut rhs[o..o + ns],
            );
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
            metocean: !m.is_ww3_gpu(),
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
        backend.sources(self, m, dt, va, mat, rhs);
        if !backend.device_action() {
            for (i, v) in va.iter_mut().enumerate() {
                let ip = i / ns;
                let cg = self.cg[ip * (nk + 2) + 1 + i % ns / nth];
                *v = ww3_kernels::pdlib::to_transport(*v, cg, m.clats[ip]);
            }
        }
        backend.transport(self, m, dt, va, mat, rhs);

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
        if !backend.device_action() {
            for (i, v) in va.iter_mut().enumerate() {
                let ip = i / ns;
                let cg = self.cg[ip * (nk + 2) + 1 + i % ns / nth];
                *v = ww3_kernels::pdlib::to_action(*v, cg, m.clats[ip]);
            }
        }
        iter
    }
}

use ww3_kernels::pdlib::{Stop, System};
pub trait Halo: ww3_kernels::pdlib::Exchange {
    fn outgoing(&self) -> &[usize];
    fn incoming(&self) -> &[usize];
    /// Spectra packed in outgoing and incoming node order, grouped by peer.
    fn sync_packed(&self, send: &[f32], recv: &mut [f32]);
}
pub fn source_params(m: &ModDef) -> ww3_kernels::pdlib::SourceParams {
    ww3_kernels::pdlib::SourceParams {
        nk: m.nk,
        nth: m.nth,
        sdbc1: m.sdbc1,
        sdbc2: m.sdbc2,
        fdonly: m.fdonly as u32,
        fte: m.fte,
        ftf: m.ftf,
        ftwn: m.ftwn,
    }
}
pub trait Solver {
    /// Device assembly converts VA after sources and restores it before download.
    fn device_action(&self) -> bool {
        false
    }
    fn sources(
        &mut self,
        d: &Domain,
        m: &ModDef,
        dt: f32,
        va: &[f32],
        matrix: &mut [f32],
        rhs: &mut [f32],
    ) {
        d.sources(m, dt, va, matrix, rhs);
    }
    fn transport(
        &mut self,
        d: &Domain,
        m: &ModDef,
        dt: f32,
        va: &[f32],
        matrix: &mut [f32],
        rhs: &mut [f32],
    ) {
        d.transport(m, dt, va, matrix, rhs);
        d.refract(dt, matrix);
    }
    fn field_owned(&self, _: usize) -> bool {
        true
    }
    fn restart_local(&self, _: usize) -> bool {
        true
    }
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
