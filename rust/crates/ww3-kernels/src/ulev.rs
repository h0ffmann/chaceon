// SPDX-License-Identifier: MPL-2.0
//! Resident spectral redistribution in W3ULEV, model/src/w3updtmd.F90 at 92e2cf66.
//! Each direction visits points in order because RD2 survives a skipped redistribution.

use crate::real::Real;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Level {
    pub nth: u32,
    pub nk: u32,
    pub fachfa: Real,
}

#[allow(clippy::too_many_arguments)]
pub fn remap(p: &Level, ith: usize, action: &[i32], dsip: &[Real], old_wn: &[Real], old_cg: &[Real],
             wn: &[Real], cg: &[Real], ta: &mut [Real], va: &mut [Real]) {
    let (nth, nk) = (p.nth as usize, p.nk as usize);
    if ith >= nth { return; }
    let mut rd2 = 0.;
    let mut sea = 0;
    while sea < action.len() {
        let mode = action[sea];
        let sp = sea * nth * nk + ith;
        sea += 1;
        if mode == 0 { continue; }
        let w = sea * (nk + 2);
        let mut k = 1;
        while k <= nk {
            let i = (k - 1) * nth;
            if mode == 2 {
                ta[i + ith] = va[sp + i] * (dsip[k] / old_cg[w + k]);
            }
            va[sp + i] = 0.;
            k += 1;
        }
        if mode == 1 { continue; }

        let (mut ik, mut i1, mut i2) = (1, 1, 2);
        if old_wn[w + 1] < wn[w + 1] {
            i1 = 0;
            i2 = 1;
            while ik <= nk && old_wn[w + ik + 1] < wn[w + 1] {
                ik += 1;
            }
        }
        while ik <= nk {
            while i1 <= nk && old_wn[w + ik] > wn[w + i2] {
                i1 += 1;
                if i1 <= nk { i2 = i1 + 1; }
            }
            if i1 > nk { break; }
            let rd1 = if i1 == 0 {
                (wn[w + 1] - old_wn[w + ik]) / (dsip[1] / cg[w + 1])
            } else {
                (wn[w + i2] - old_wn[w + ik]) / (wn[w + i2] - wn[w + i1])
            };
            rd2 = 1. - rd1;
            let a = ta[ith + (ik - 1) * nth];
            if i1 >= 1 { va[sp + (i1 - 1) * nth] += rd1 * a; }
            if i2 <= nk { va[sp + (i2 - 1) * nth] += rd2 * a; }
            ik += 1;
        }
        k = 1;
        while k <= nk {
            va[sp + (k - 1) * nth] /= dsip[k] / cg[w + k];
            k += 1;
        }
        if i2 <= nk && rd2 <= 0.95 {
            k = i2.max(2);
            while k <= nk {
                va[sp + (k - 1) * nth] = p.fachfa * va[sp + (k - 2) * nth];
                k += 1;
            }
        }
    }
}
