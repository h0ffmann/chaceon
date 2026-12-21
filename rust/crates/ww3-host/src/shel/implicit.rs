// SPDX-License-Identifier: MPL-2.0
//! Single-rank PDLIB, regional grid with fixed depths and no currents.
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
pub(super) fn run(m: &ModDef, mut r: Run, dir: &str) {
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
            dtdyn[i + 1] = UNDEF;
            fcut[i + 1] = UNDEF;
            src[i + 1].charn = UNDEF;
        }
    }
    let pts = points(m, &r.points);
    let mut pnt = (r.point.1 > 0 && !pts.is_empty()).then(|| point_file(dir, m, &pts));
    let mut grd = (r.field.1 > 0)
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
        if due(time, r.field) {
            grd.as_mut().unwrap().write(
                m,
                &mut Input {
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
        if due(time, r.point)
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
        if time > r.time0 && due(time, r.restart) {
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
        d.step(m, dt, &mut s.va[ns..], &mut work);
        for i in 0..n {
            if sta[i] == 1 {
                dtdyn[i + 1] = dt;
            }
        }
        tick21(&mut time, dt);
    }
}
