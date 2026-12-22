// SPDX-License-Identifier: MPL-2.0
//! PDLIB, regional grid with fixed depths and no currents.
use super::*;
use crate::pdlib::Domain;

fn points(m: &ModDef, list: &[(Real, Real, String)]) -> Vec<Point> {
    // IS_IN_UNGRID, w3triamd.F90:1582-1762.
    let mesh = m.mesh.as_ref().unwrap();
    list.iter()
        .filter_map(|&(x, y, ref name)| {
            mesh.triangles.iter().find_map(|&t| {
                let mut rd = [0.; 4];
                for i in 0..3 {
                    let [x1, y1] = mesh.xy[t[(i + 1) % 3]];
                    let [x2, y2] = mesh.xy[t[(i + 2) % 3]];
                    let det = |a: f64, b: f64| (b - y1) * (x2 - x1) - (a - x1) * (y2 - y1);
                    let [a, b] = mesh.xy[t[i]];
                    let sg = det(a, b);
                    let s = det(x as f64, y as f64);
                    if sg * s < 0. {
                        return None;
                    }
                    rd[i] = (s / sg) as f32;
                }
                rd[2] = 1. - rd[0] - rd[1];
                let [a, b, c] = t.map(|i| i as i32 + 1);
                Some(Point {
                    x,
                    y,
                    name: name.clone(),
                    ix: [a, b, c, 1],
                    iy: [1; 4],
                    rd,
                })
            })
        })
        .collect()
}
fn due(t: Time, (start, period, end): (Time, i32, Time)) -> bool {
    if period <= 0 || t < start || t > end {
        return false;
    }
    // Keep sub-minute offsets when the schedule begins years before the run.
    let days = dsec21([start[0], 0], [t[0], 0]) as i64;
    let clock = dsec21([t[0], start[1]], t) as i64;
    (days + clock) % (period as i64) == 0
}
pub fn run(m: &ModDef, mut r: Run, dir: &str, backend: &mut dyn crate::pdlib::Solver) {
    assert!(
        r.current.is_none()
            && r.level.is_none()
            && r.ice.is_none()
            && !std::path::Path::new(&format!("{dir}/nest.ww3")).exists(),
        "PDLIB requires static depth without currents, ice or nested boundary input"
    );
    assert!(
        r.fields.split_whitespace().all(|field| matches!(
            field,
            "HS" | "LM"
                | "T02"
                | "T01"
                | "T0M1"
                | "UST"
                | "CHA"
                | "CGE"
                | "DTD"
                | "FC"
                | "CFX"
                | "CFD"
                | "QP"
                | "QKK"
        )),
        "unsupported PDLIB field output"
    );
    assert!(
        r.track.1 == 0 || r.track.2 < r.time0 || r.track.0 > r.timen,
        "PDLIB track output is unsupported"
    );
    let d = Domain::new(m);
    let mut work = d.workspace();
    let n = m.nsea as usize;
    let ns = (m.nk * m.nth) as usize;
    let (mut sta, mut st2) = unpack(&m.maptmp);
    let mut s = iors::read(
        &format!("{dir}/restart.ww3"),
        m,
        r.time0,
        &mut sta,
        &mut st2,
    );
    assert_eq!(s.rstype, 0, "PDLIB requires a cold restart");
    let z = vec![0.; n + 1];
    let mut depth = z.clone();
    depth[1..].copy_from_slice(&d.depth);
    let pad = |a: &[Real]| {
        let mut v = vec![0.; m.nk as usize + 2];
        v.extend_from_slice(a);
        v
    };
    let cg = pad(&d.cg);
    let wn = pad(&d.wn);
    let mut src = vec![SrceOut::default(); n + 1];
    let mut dtdyn = vec![1.; n + 1];
    let mut fcut = vec![m.sig[m.nk as usize] * TPIINV; n + 1];
    for i in 0..n {
        if depth[i + 1] <= 0. {
            sta[i] = -sta[i].abs();
            st2[i] |= 2;
            s.va[(i + 1) * ns..(i + 2) * ns].fill(0.);
        }
        if sta[i] != 1 {
            s.ust[i + 1] = UNDEF;
            s.ustdir[i + 1] = UNDEF;
            if m.is_ww3_gpu() || sta[i] < 0 || !backend.field_owned(i) {
                src[i + 1].charn = UNDEF;
            }
            dtdyn[i + 1] = UNDEF;
            fcut[i + 1] = UNDEF;
        }
    }
    let writer = backend.writer();
    let pts = points(m, &r.points);
    let mut pnt = (writer && r.point.1 > 0 && !pts.is_empty()).then(|| point_file(dir, m, &pts));
    let mut grd = (writer && r.field.1 > 0)
        .then(|| Grd::new(&format!("{dir}/out_grd.ww3"), m, iogo::ids(&r.fields, m)));
    let iceh = vec![m.iicehinit; n + 1];
    let mut time = r.time0;
    let mut ua = z.clone();
    let mut ud = z.clone();
    let mut asv = vec![UNDEF; n + 1];
    let mut rst = 0;
    loop {
        if let Some(f) = &mut r.wind {
            if f.tfn[0] == -1 || dsec21(time, f.tfn) <= 0. {
                f.next(time, r.timen);
            }
            let u = polar(m, f);
            let rd = dsec21(f.tf0, time) / dsec21(f.tf0, f.tfn).max(1e-7);
            for i in 1..=n {
                ua[i] = u.a0[i] + rd * u.ai[i];
                ud[i] = u.d0[i] + rd * u.di[i];
                asv[i] = u.s0[i] + rd * u.si[i];
            }
        }
        if writer && due(time, r.field) {
            grd.as_mut().unwrap().write(
                m,
                &mut Input {
                    point_ranks: 1, // PDLIB does not use cyclic structured ownership.
                    time,
                    va: &s.va,
                    mapsta: &sta,
                    mapst2: &st2,
                    cg: &cg,
                    wn: &wn,
                    dw: &depth,
                    wlv: &s.wlv,
                    ice: &s.ice,
                    ua: &ua,
                    ud: &ud,
                    asv: &asv,
                    ust: &mut s.ust,
                    ustdir: &mut s.ustdir,
                    src: &src,
                    dtdyn: &dtdyn,
                    fcut: &fcut,
                    cflxy: &z,
                    u10: &ua,
                    u10d: &ud,
                    wavnu: &ww3_kernels::pdlib::wavnu3,
                    asf: &s.asf,
                    whitecap: &[],
                    cx: &z,
                    cy: &z,
                    prt: None,
                },
            );
        }
        if writer
            && due(time, r.point)
            && let Some(p) = &mut pnt
        {
            let wind = Winds {
                ua: &ua,
                ud: &ud,
                asv: &asv,
                cx: &z,
                cy: &z,
            };
            write_points(
                p, time, &pts, m, &sta, &s.va, &depth, &cg, &s.ice, &iceh, &wind,
            );
        }
        if writer && time > r.time0 && due(time, r.restart) {
            if !m.is_ww3_gpu() {
                // W3IORS writes the restart rank's wind arrays. Under ST0,
                // nodes outside that rank's local mesh retain their cold defaults.
                for (i, &status) in sta.iter().enumerate() {
                    if status != 1 && !backend.restart_local(i) {
                        s.ust[i + 1] = 1.0e-5;
                        s.ustdir[i + 1] = 0.;
                    }
                }
            }
            rst += 1;
            iors::write(
                &format!("{dir}/restart{rst:03}.ww3"),
                m,
                &mut s,
                time,
                &sta,
                &st2,
            );
        }
        let left = dsec21(time, r.timen);
        if left <= 0. {
            break;
        }
        let dt = left.min(m.dtmax);
        d.step_with(m, dt, &mut s.va[ns..], &mut work, backend);
        for i in 0..n {
            if sta[i] == 1 {
                dtdyn[i + 1] = dt;
            }
        }
        tick21(&mut time, dt);
    }
}

#[cfg(feature = "pdlib-mpi")]
pub fn run_distributed(
    m: &ModDef,
    r: Run,
    dir: &str,
    comm: &Par,
    solver: &mut dyn crate::pdlib::Solver,
) {
    let mut dist = distributed::Distributed::new(m, comm);
    run(
        m,
        r,
        dir,
        &mut distributed::Rank {
            dist: &mut dist,
            solver,
        },
    );
}
#[cfg(feature = "pdlib-mpi")]
mod distributed {
    use super::*;
    use mpi::collective::SystemOperation;
    use mpi::traits::*;
    use ww3_kernels::pdlib::{Exchange, Stop, System};

    // WW3@c0eacbc4 PDLIB/yowpdlibmain.F90:305-412,498-717.
    // System ParMETIS with 32-bit idx_t and real_t, as in the WW3 build.
    #[link(name = "parmetis")]
    unsafe extern "C" {
        fn ParMETIS_V3_PartGeomKway(
            dist: *mut i32,
            xa: *mut i32,
            adj: *mut i32,
            vw: *mut i32,
            aw: *mut i32,
            wgt: *mut i32,
            num: *mut i32,
            dim: *mut i32,
            xy: *mut f32,
            ncon: *mut i32,
            parts: *mut i32,
            tp: *mut f32,
            ub: *mut f32,
            opts: *mut i32,
            cut: *mut i32,
            part: *mut i32,
            comm: *mut mpi::ffi::MPI_Comm,
        ) -> i32;
    }
    pub(crate) struct Distributed<'a> {
        par: &'a Par,
        owner: Vec<usize>,
        restart_local: Vec<bool>,
        field_owned: Vec<bool>,
        ns: usize,
        send: Vec<usize>,
        recv: Vec<usize>,
        sc: Vec<usize>,
        rc: Vec<usize>,
        tx: Vec<f32>,
        rx: Vec<f32>,
    }
    impl<'a> Distributed<'a> {
        pub(crate) fn new(m: &ModDef, par: &'a Par) -> Self {
            let (n, p, r) = (m.nsea as usize, par.size(), par.rank());
            assert!(n >= p);
            let mut rows = vec![vec![]; n];
            for t in &m.mesh.as_ref().unwrap().triangles {
                for i in 0..3 {
                    for d in [1, 2] {
                        let j = t[(i + d) % 3];
                        if !rows[t[i]].contains(&j) {
                            rows[t[i]].push(j);
                        }
                    }
                }
            }
            let mut dist: Vec<_> = (0..=p).map(|q| (q * (n / p) + 1) as i32).collect();
            dist[p] = n as i32 + 1;
            let start = dist[r] as usize - 1;
            let end = dist[r + 1] as usize - 1;
            let mut xa = vec![1];
            let mut adj = vec![];
            let mut xy = vec![];
            for i in start..end {
                adj.extend(rows[i].iter().map(|j| *j as i32 + 1));
                xa.push(adj.len() as i32 + 1);
                xy.extend([m.xgrd[i], m.ygrd[i]]);
            }
            let world = mpi::topology::SimpleCommunicator::world();
            let mut local = vec![0i32; n];
            let mut global = vec![0i32; n];
            // The C API may rebase its input arrays in place. All buffers are private.
            let status = unsafe {
                ParMETIS_V3_PartGeomKway(
                    dist.as_mut_ptr(),
                    xa.as_mut_ptr(),
                    adj.as_mut_ptr(),
                    vec![1; end - start].as_mut_ptr(),
                    vec![1; adj.len()].as_mut_ptr(),
                    &mut 0,
                    &mut 1,
                    &mut 2,
                    xy.as_mut_ptr(),
                    &mut 1,
                    &mut (p as i32),
                    vec![1. / p as f32; p].as_mut_ptr(),
                    &mut 1.01,
                    [1, 0, 15].as_mut_ptr(),
                    &mut 0,
                    local[start..].as_mut_ptr(),
                    &mut world.as_raw(),
                )
            };
            assert_eq!(status, 1, "ParMETIS failed");
            world.all_reduce_into(&local[..], &mut global[..], SystemOperation::sum());
            let owner: Vec<_> = global
                .iter()
                .map(|&q| {
                    assert!((1..=p as i32).contains(&q));
                    q as usize - 1
                })
                .collect();
            let restart_local = rows
                .iter()
                .enumerate()
                .map(|(i, row)| owner[i] == p - 1 || row.iter().any(|&j| owner[j] == p - 1))
                .collect();
            // MetOcean pdlib_field_vec.F90:1309-1333 unpacks the output
            // rank first, followed by the other ranks in ascending order.
            // The local output arrays include halos.
            let field_rank = p.saturating_sub(2);
            let order = |rank| if rank == field_rank { 0 } else { rank + 1 };
            let field_owned = rows
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    let own = order(owner[i]);
                    row.iter().all(|&j| order(owner[j]) <= own)
                })
                .collect();
            let ns = (m.nth * m.nk) as usize;
            let mut send = vec![];
            let mut recv = vec![];
            let mut sc = vec![0; p];
            let mut rc = vec![0; p];
            for q in 0..p {
                if q == r {
                    continue;
                }
                for (i, row) in rows.iter().enumerate() {
                    if owner[i] == r && row.iter().any(|&j| owner[j] == q) {
                        send.push(i);
                        sc[q] += ns;
                    }
                    if owner[i] == q && row.iter().any(|&j| owner[j] == r) {
                        recv.push(i);
                        rc[q] += ns;
                    }
                }
            }
            let tx = vec![0.; send.len() * ns];
            let rx = vec![0.; recv.len() * ns];
            Self {
                par,
                owner,
                restart_local,
                field_owned,
                ns,
                send,
                recv,
                sc,
                rc,
                tx,
                rx,
            }
        }
    }
    impl Exchange for Distributed<'_> {
        fn owns(&self, i: usize) -> bool {
            self.owner[i] == self.par.rank()
        }
        fn sync(&mut self, va: &mut [f32]) {
            let ns = self.ns;
            for (&i, x) in self.send.iter().zip(self.tx.chunks_exact_mut(ns)) {
                x.copy_from_slice(&va[i * ns..(i + 1) * ns]);
            }
            self.par
                .alltoallv(&self.tx, &self.sc, &mut self.rx, &self.rc);
            for (&i, x) in self.recv.iter().zip(self.rx.chunks_exact(ns)) {
                va[i * ns..(i + 1) * ns].copy_from_slice(x);
            }
        }
        fn count(&self, n: usize) -> usize {
            let mut total = 0i32;
            mpi::topology::SimpleCommunicator::world().all_reduce_into(
                &(n as i32),
                &mut total,
                SystemOperation::sum(),
            );
            total as usize
        }
    }
    impl crate::pdlib::Halo for Distributed<'_> {
        fn outgoing(&self) -> &[usize] {
            &self.send
        }
        fn incoming(&self) -> &[usize] {
            &self.recv
        }
        fn sync_packed(&self, send: &[f32], recv: &mut [f32]) {
            assert_eq!(send.len(), self.tx.len());
            assert_eq!(recv.len(), self.rx.len());
            self.par.alltoallv(send, &self.sc, recv, &self.rc);
        }
    }
    pub(super) struct Rank<'a, 'b> {
        pub(super) dist: &'a mut Distributed<'b>,
        pub(super) solver: &'a mut dyn crate::pdlib::Solver,
    }
    impl crate::pdlib::Solver for Rank<'_, '_> {
        fn device_action(&self) -> bool {
            self.solver.device_action()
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
            self.solver.sources(d, m, dt, va, matrix, rhs);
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
            self.solver.transport(d, m, dt, va, matrix, rhs);
        }
        fn field_owned(&self, node: usize) -> bool {
            self.dist.field_owned[node]
        }
        fn restart_local(&self, node: usize) -> bool {
            self.dist.restart_local[node]
        }
        fn writer(&self) -> bool {
            self.dist.par.rank() == 0
        }
        fn solve(
            &mut self,
            s: &System,
            va: &mut [f32],
            done: &mut [bool],
            sum: &mut [f64],
            stop: &Stop,
        ) -> usize {
            let it = self
                .solver
                .partition(s, va, done, sum, stop, Some(self.dist));
            let d = &self.dist;
            // Restore global node order for the replicated host assembly and file writers.
            let world = mpi::topology::SimpleCommunicator::world();
            for q in 0..d.par.size() {
                let nodes = d
                    .owner
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &o)| (o == q).then_some(i));
                let mut data = Vec::new();
                for i in nodes.clone() {
                    data.extend_from_slice(&va[i * d.ns..(i + 1) * d.ns]);
                }
                world
                    .process_at_rank(q as i32)
                    .broadcast_into(&mut data[..]);
                for (i, x) in nodes.zip(data.chunks_exact(d.ns)) {
                    va[i * d.ns..(i + 1) * d.ns].copy_from_slice(x);
                }
            }
            it
        }
    }
}
