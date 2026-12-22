// SPDX-License-Identifier: MPL-2.0
//! Compare every post-solve spectrum from a single-rank PDLIB capture.
//! A short or overlong capture is an error, including at a step boundary.
use std::io::{BufReader, Read};
use ww3_host::{
    grid::unpack,
    iors,
    nml::read_case,
    pdlib::Domain,
    wtime::{dsec21, tick21},
};

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("usage: pdlib_cmp CASE CAPTURE");
    let mut capture =
        BufReader::new(std::fs::File::open(args.next().expect("missing capture")).unwrap());
    let (m, r) = read_case(&dir);
    let domain = Domain::new(&m);
    let mut work = domain.workspace();
    let ns = (m.nk * m.nth) as usize;
    let (mut sta, mut st2) = unpack(&m.maptmp);
    let mut state = iors::read(
        &format!("{dir}/restart.ww3"),
        &m,
        r.time0,
        &mut sta,
        &mut st2,
    );
    assert_eq!(state.rstype, 0, "expected COLD");
    let va = &mut state.va[ns..];
    for (v, &depth) in va.chunks_exact_mut(ns).zip(&domain.depth) {
        if depth <= 0. {
            v.fill(0.);
        }
    }
    let mut expected = vec![0; va.len() * 4];
    let mut time = r.time0;
    let mut steps = 0;
    while time < r.timen {
        let dt = m.dtmax.min(dsec21(time, r.timen));
        domain.step(&m, dt, va, &mut work);
        tick21(&mut time, dt);
        steps += 1;
        capture
            .read_exact(&mut expected)
            .expect("short spectrum capture");
        for (j, (v, b)) in va.iter().zip(expected.chunks_exact(4)).enumerate() {
            assert_eq!(
                v.to_ne_bytes(),
                b,
                "step {steps}, node {}, spectral bin {}",
                j / ns + 1,
                j % ns + 1
            );
        }
    }
    assert!(
        steps > 0 && capture.read(&mut [0]).unwrap() == 0,
        "empty run or trailing capture data"
    );
    println!(
        "{steps} steps, {} values per step, byte-identical",
        va.len()
    );
}
