// SPDX-License-Identifier: MPL-2.0
//! One binding order for both resident-spectrum backends.
use super::Gpu;
use ww3_host::shel::Device;
use ww3_kernels::pro3::{Ktp3Params, Ktp3Point, Ktp3Tables, Xyp3Params, Xyp3Tables};
use ww3_kernels::real::Real;
use ww3_kernels::sin4::{Sin4Out, Spr4Out};
use ww3_kernels::srce::{SrceOut, SrceParams, SrcePoint, SrceTables, work_lens, work_small};

pub(super) fn bytes<T>(v: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) }
}

#[derive(Clone, Copy)]
pub(super) enum Which {
    Xyp3,
    Ktp3,
    Srce,
    Ulev,
}

impl Device for Gpu {
    fn va_write(&mut self, va: &[Real]) {
        self.upload(va);
    }

    fn va_read(&mut self, va: &mut [Real]) {
        self.download(va);
    }

    fn va_zero(&mut self, offset: usize, len: usize) {
        self.zero_spectrum(offset, len);
    }

    fn invalidate_grid_tables(&mut self) {
        self.tables.fill(false);
    }

    fn ulev(&mut self, p: &ww3_kernels::ulev::Level, action: &[i32], dsip: &[Real], old_wn: &[Real],
            old_cg: &[Real], wn: &[Real], cg: &[Real]) {
        let w = Which::Ulev;
        self.put(w, 0, bytes(std::slice::from_ref(p)));
        self.put(w, 1, bytes(action));
        for (i, v) in [dsip, old_wn, old_cg, wn, cg].into_iter().enumerate() {
            self.put(w, i + 2, bytes(v));
        }
        self.scratch(w, 7, 4 * p.nth as usize * p.nk as usize);
        self.run(w, p.nth as usize);
    }

    fn whitecap_read(&mut self, w: &mut [Real]) {
        if self.tables[2] {
            self.get(Which::Srce, 50, w);
        }
    }

    fn xyp3(&mut self, p: &Xyp3Params, t: &Xyp3Tables, dtg: Real, yfirst: bool, nspec: usize, bnd: Option<ww3_kernels::pro3::Xyp3Bnd<'_>>) {
        let (nx, ny, nsea) = (p.nx as usize, p.ny as usize, p.nsea as usize);
        let w = Which::Xyp3;
        self.put(w, 0, bytes(std::slice::from_ref(p)));
        self.put(w, 1, bytes(&[nspec as i32, yfirst as i32]));
        self.put(w, 2, bytes(&[dtg]));
        // W3IOBC can clear FLBPI at EOF. Keep the allocations but disable the old spectra.
        if let Some(b) = bnd.filter(|b| !b.isbpi.is_empty()) {
            self.put(w, 41, bytes(&[b.t0, b.t0n, 1f32]));
            self.put(w, 42, bytes(b.isbpi));
            self.put(w, 43, bytes(b.bbpi0));
            self.put(w, 44, bytes(b.bbpin));
            self.boundary_bound = true;
        } else {
            self.put(w, 41, bytes(&[0f32; 3]));
            if !self.boundary_bound {
                self.boundary_bound = true;
                for i in 42..=44 {
                    self.scratch(w, i, 4);
                }
            }
        }
        self.put(w, 21, bytes(t.cx));
        self.put(w, 22, bytes(t.cy));
        if !self.tables[0] {
            self.tables[0] = true;
            let tables: [(usize, &[u8]); 20] = [
                (3, bytes(t.sig)), (4, bytes(t.ecos)), (5, bytes(t.esin)), (6, bytes(t.mapsf)), (7, bytes(t.mapsta)),
                (8, bytes(t.mapstx)), (9, bytes(t.mapaxy)), (10, bytes(t.mapcxy)), (11, bytes(t.mapx2)),
                (12, bytes(t.mapy2)), (13, bytes(t.maptrn)), (14, bytes(t.clats)), (15, bytes(t.dpdx)),
                (16, bytes(t.dpdy)), (17, bytes(t.dqdx)), (18, bytes(t.dqdy)), (19, bytes(t.gsqrt)), (20, bytes(t.cg)),
                (23, bytes(t.atrnx)), (24, bytes(t.atrny)),
            ];
            for (i, b) in tables {
                self.put(w, i, b);
            }
            self.scratch(w, 25, 4 * (nx + 3) * ny * nspec);
            for i in 26..34 {
                self.scratch(w, i, 4 * nsea * nspec);
            }
            self.scratch(w, 34, 4 * (nx + 1) * ny * nspec);
            self.scratch(w, 35, 4 * (nx + 1) * ny * nspec);
            self.scratch(w, 36, 4 * (nx + 1) * ny * nspec);
            self.scratch(w, 37, 4 * nx * ny * nspec);
            self.scratch(w, 38, 4 * (nx + 3) * ny * nspec);
            self.scratch(w, 39, 4 * (nx + 1) * ny * nspec);
        }
        self.run(w, nspec);
    }

    fn ktp3(&mut self, p: &Ktp3Params, t: &Ktp3Tables, pts: &[Ktp3Point], active: &[u32], cg: &[Real], wn: &[Real]) {
        let (nk, nth, n) = (p.nk as usize, p.nth as usize, pts.len());
        let nk2 = nk + 2;
        let w = Which::Ktp3;
        self.put(w, 0, bytes(std::slice::from_ref(p)));
        self.put(w, 1, bytes(pts));
        if !self.tables[1] {
            self.tables[1] = true;
            let tables: [&[u8]; 12] = [
                bytes(t.sig), bytes(t.dsip), bytes(t.ecos), bytes(t.esin), bytes(t.ec2), bytes(t.esc), bytes(t.es2),
                bytes(t.mapwn), bytes(t.mapth2), bytes(t.mapwn2), bytes(cg), bytes(wn),
            ];
            for (i, b) in tables.iter().enumerate() {
                self.put(w, 2 + i, b);
            }
            self.put(w, 25, bytes(active));
            self.scratch(w, 15, 4 * nk2 * n);
            self.scratch(w, 16, 4 * nk * n);
            self.scratch(w, 17, 4 * nk * n);
            self.scratch(w, 18, 4 * nth * n);
            self.scratch(w, 19, 4 * nk2 * (nth + 3) * n);
            self.scratch(w, 20, 4 * nk2 * (nth + 1) * n);
            self.scratch(w, 21, 4 * nk2 * (nth + 2) * n);
            self.scratch(w, 22, 4 * nk2 * (nth + 1) * n);
            self.scratch(w, 23, 4 * nk2 * nth * n);
            self.scratch(w, 24, 4 * nk2 * (nth + 1) * n);
        }
        self.run(w, n);
    }

    fn srce(
        &mut self,
        p: &SrceParams,
        t: &SrceTables,
        pts: &[SrcePoint],
        active: &[u32],
        wn1: &[Real],
        cg1: &[Real],
        out: &mut [SrceOut],
    ) {
        let (n, nspec) = (pts.len(), p.nspec as usize);
        let w = Which::Srce;
        self.put(w, 23, bytes(pts));
        if !self.tables[2] {
            self.tables[2] = true;
            let (l_snl, l_sds, l_ids) = work_lens(p);
            let tables: [(usize, &[u8]); 27] = [
                (0, bytes(std::slice::from_ref(p))), (1, bytes(t.sig)), (2, bytes(t.sig2)), (3, bytes(t.dden)),
                (4, bytes(t.dden2)), (5, bytes(t.ec2)), (6, bytes(t.es2)), (7, bytes(t.esc)), (8, bytes(t.ecos)),
                (9, bytes(t.esin)), (10, bytes(t.af11)), (11, bytes(t.pm)), (12, bytes(t.ic)),
                (13, bytes(t.satindices)), (14, bytes(t.satweights)), (15, bytes(t.cumulw)), (16, bytes(t.iktab)),
                (17, bytes(t.dcki)), (18, bytes(t.qbi)), (19, bytes(t.fwtable)), (20, bytes(t.tauhft)),
                (21, bytes(t.tauhft2)), (22, bytes(t.taut)), (24, bytes(wn1)), (25, bytes(cg1)), (53, bytes(active)),
                (54, bytes(t.erftable)),
            ];
            for (i, b) in tables {
                self.put(w, i, b);
            }
            // Source threads skip inactive points. Retain host diagnostics
            // when an ice update changes the active mask.
            self.put(w, 27, bytes(out));
            for i in 28..46 {
                self.scratch(w, i, n * nspec * 4);
            }
            self.scratch(w, 46, n * l_snl * 4);
            self.scratch(w, 47, n * l_sds * 4);
            self.scratch(w, 48, n * l_ids * 4);
            self.scratch(w, 49, n * work_small(p) * 4);
            // ST6 writes WCH only. WCC, WCF and WCM retain WW3’s initial UNDEF.
            if p.st6.enabled != 0 {
                self.put(w, 50, bytes(&vec![ww3_host::iogo::UNDEF; 4 * n]));
            } else {
                self.scratch(w, 50, n * 16);
            }
            self.scratch(w, 51, n * size_of::<Sin4Out>());
            self.scratch(w, 52, n * size_of::<Spr4Out>());
            self.scratch(w, 55, if p.btopt == ww3_kernels::srce::SRCE_BT4 { n * 3 * 4 } else { 4 });
        }
        self.run(w, n);
        self.get(w, 27, out);
    }
}
