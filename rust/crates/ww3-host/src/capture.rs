// SPDX-License-Identifier: MPL-2.0
//! Reads what `regtests/capture/snl1.py` recorded from the reference.

use crate::insnl1::{Snl1Tables, insnl1};
use ww3_kernels::sds4::{Sds4Params, Sds4Point};
use ww3_kernels::sin4::{Sin4Out, Sin4Params, Sin4Point, Spr4Params, Spr4Point};
use ww3_kernels::snl1::Snl1Params;
use ww3_kernels::srce::{SrceParams, SrcePoint};

/// One `W3SNL1` call: its inputs and the reference's outputs.
pub struct Snl1Call {
    pub kdmean: f32,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// `ints`: NK NTH NSPEC NFR NFRHGH NFRCHG NSPECX NSPECY. `reals`: LAM XFR DTH FACHFE KDCON KDMN SNLC1
/// SNLS1 SNLS2 SNLS3 DAL1-3 AWG1-8 SWG1-8. `pm` and `ic` are interleaved per `ISP`.
pub struct Snl1Capture {
    pub ints: Vec<i32>,
    pub reals: Vec<f32>,
    pub sig: Vec<f32>,
    pub af11: Vec<f32>,
    pub pm: Vec<i32>,
    pub ic: Vec<i32>,
    pub calls: Vec<Snl1Call>,
}

struct Reader {
    b: Vec<u8>,
    p: usize,
}

impl Reader {
    fn u32s(&mut self, n: usize) -> Vec<u32> {
        let v = self.b[self.p..self.p + 4 * n]
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        self.p += 4 * n;
        v
    }
    fn ints(&mut self, n: usize) -> Vec<i32> {
        self.u32s(n).into_iter().map(|u| u as i32).collect()
    }
    fn reals(&mut self, n: usize) -> Vec<f32> {
        self.u32s(n).into_iter().map(f32::from_bits).collect()
    }
    fn columns(&mut self, count: usize, rows: usize) -> Vec<i32> {
        let c: Vec<Vec<i32>> = (0..count).map(|_| self.ints(rows)).collect();
        (0..rows).flat_map(|i| c.iter().map(move |col| col[i])).collect()
    }
}

impl Snl1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SNL1");
        let ints = r.ints(8);
        let (nk, nspec, nspecx) = (ints[0] as usize, ints[2] as usize, ints[6] as usize);
        let reals = r.reals(29);
        let sig = r.reals(nk + 2);
        let af11 = r.reals(nspecx);
        let pm = r.columns(16, nspecx);
        let ic = r.columns(16, nspec);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let kdmean = r.reals(1)[0];
            let (a, cg) = (r.reals(nspec), r.reals(nk));
            let (s, d) = (r.reals(nspec), r.reals(nspec));
            calls.push(Snl1Call { kdmean, a, cg, s, d });
        }
        Self { ints, reals, sig, af11, pm, ic, calls }
    }

    /// `INSNL1` from the namelist values the capture holds.
    pub fn rebuild(&self) -> Snl1Tables {
        let (i, f) = (&self.ints, &self.reals);
        let given = Snl1Params {
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            fachfe: f[3],
            kdcon: f[4],
            kdmn: f[5],
            snlc1: f[6],
            snls1: f[7],
            snls2: f[8],
            snls3: f[9],
            ..Default::default()
        };
        insnl1(given, f[2], f[1], f[0], &self.sig)
    }
}

/// `first extent, count, data`, as `regtests/capture/common.py` writes an array.
pub struct Table<T> {
    pub extent: i32,
    pub data: Vec<T>,
}

/// One `W3SDS4` call: its inputs and the reference's outputs.
pub struct Sds4Call {
    pub point: Sds4Point,
    pub whitecap_in: Vec<f32>,
    pub a: Vec<f32>,
    pub k: Vec<f32>,
    pub cg: Vec<f32>,
    pub srhs: Vec<f32>,
    pub ddiag: Vec<f32>,
    pub brlambda: Vec<f32>,
    pub whitecap: Vec<f32>,
}

pub struct Sds4Capture {
    pub params: Sds4Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub ec2: Vec<f32>,
    pub es2: Vec<f32>,
    pub esc: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub satindices: Vec<i32>,
    pub satweights: Vec<f32>,
    pub cumulw: Vec<f32>,
    pub iktab: Vec<i32>,
    pub dcki: Vec<f32>,
    pub qbi: Vec<f32>,
    pub calls: Vec<Sds4Call>,
}

impl Reader {
    fn table_i(&mut self) -> Table<i32> {
        let h = self.ints(2);
        Table { extent: h[0], data: self.ints(h[1] as usize) }
    }
    fn table_r(&mut self) -> Table<f32> {
        let h = self.ints(2);
        Table { extent: h[0], data: self.reals(h[1] as usize) }
    }
}

impl Sds4Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SDS4");
        let i = r.ints(11);
        let ssdsc = r.table_r().data;
        let ssdsbm = r.table_r().data;
        let f = r.reals(7);
        let sig = r.table_r().data;
        let dden = r.table_r().data;
        let (ec2, es2, esc) = (r.table_r().data, r.table_r().data, r.table_r().data);
        let (ecos, esin) = (r.table_r().data, r.table_r().data);
        let satindices = r.table_i();
        let satweights = r.table_r();
        let cumulw = r.table_r();
        let iktab = r.table_i();
        let dcki = r.table_r();
        let qbi = r.table_r();
        assert_eq!(dden.len(), i[0] as usize);
        let mut params = Sds4Params {
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            dikcumul: i[3],
            ssdsbrfdf: i[4],
            ssdsiso: i[5],
            nkhs: i[6],
            nkd: i[7],
            ndtab: i[8],
            flogrd57: i[9] as u32,
            flogrd58: i[10] as u32,
            sat_n: satindices.extent,
            cumul_n: cumulw.extent,
            ssdsbr: f[0],
            ssdsbt: f[1],
            ssdsp: f[2],
            ssdsdth: f[3],
            dth: f[4],
            aairgb: f[5],
            aaircmin: f[6],
            ..Default::default()
        };
        params.ssdsc.copy_from_slice(&ssdsc);
        params.ssdsbm.copy_from_slice(&ssdsbm);
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let s = r.reals(5);
            let point = Sds4Point { ustar: s[0], usdir: s[1], depth: s[2], dair: s[3], dlwmean: s[4] };
            calls.push(Sds4Call {
                point,
                whitecap_in: r.reals(4),
                a: r.reals(nspec),
                k: r.reals(nk),
                cg: r.reals(nk),
                srhs: r.reals(nspec),
                ddiag: r.reals(nspec),
                brlambda: r.reals(nspec),
                whitecap: r.reals(4),
            });
        }
        Self {
            params,
            sig,
            dden,
            ec2,
            es2,
            esc,
            ecos,
            esin,
            satindices: satindices.data,
            satweights: satweights.data,
            cumulw: cumulw.data,
            iktab: iktab.data,
            dcki: dcki.data,
            qbi: qbi.data,
            calls,
        }
    }
}

/// One `W3SIN4` call: its inputs and the reference's outputs.
pub struct Sin4Call {
    pub point: Sin4Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub k: Vec<f32>,
    pub out: Sin4Out,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
    pub llws: Vec<u32>,
}

/// What `regtests/capture/sin4.py` records: the kernel's tables, `INSIN4`'s inputs and outputs, calls.
pub struct Sin4Capture {
    pub ints: Vec<i32>,
    /// BBETA ZZWND AALPHA ZZALP TTAUWSHELTER SSINTHP ZZ0RAT DTH ZZ0MAX FACHFE XFR SSDSCOS SSDSBRF1
    /// SSDSBINT SSDSPBK SSDSABK SSDSHCK SSDSBCK SSDSDTH, then DELUST DELTAIL DELTAUW DELU DELALP DELAB.
    pub reals: Vec<f32>,
    pub sswellf: Vec<f32>,
    pub ssdsc: Vec<f32>,
    pub sig: Vec<f32>,
    pub sig2: Vec<f32>,
    pub dden: Vec<f32>,
    pub dden2: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub th: Vec<f32>,
    pub dsip: Vec<f32>,
    pub fwtable: Vec<f32>,
    pub taut: Vec<f32>,
    pub tauhft: Vec<f32>,
    pub tauhft2: Vec<f32>,
    pub satindices: Table<i32>,
    pub satweights: Table<f32>,
    pub cumulw: Table<f32>,
    pub iktab: Table<i32>,
    pub dcki: Table<f32>,
    pub qbi: Table<f32>,
    pub calls: Vec<Sin4Call>,
}

impl Sin4Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIN4");
        let ints = r.ints(8);
        let reals = r.reals(25);
        let sswellf = r.table_r().data;
        let ssdsc = r.table_r().data;
        let (sig, sig2, dden, dden2) = (r.table_r().data, r.table_r().data, r.table_r().data, r.table_r().data);
        let (ecos, esin, th, dsip) = (r.table_r().data, r.table_r().data, r.table_r().data, r.table_r().data);
        let (fwtable, taut, tauhft, tauhft2) =
            (r.table_r().data, r.table_r().data, r.table_r().data, r.table_r().data);
        let satindices = r.table_i();
        let satweights = r.table_r();
        let cumulw = r.table_r();
        let iktab = r.table_i();
        let dcki = r.table_r();
        let qbi = r.table_r();
        let (nk, nspec) = (ints[0] as usize, ints[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let f = r.reals(7);
            let point = Sin4Point { ustar: f[1], drat: f[2], usdir: f[4], z0: f[5] };
            let (a, cg, k, _brlambda) = (r.reals(nspec), r.reals(nk), r.reals(nspec), r.reals(nspec));
            let o = r.reals(4);
            let out = Sin4Out { tauwx: o[0], tauwy: o[1], tauwnx: o[2], tauwny: o[3] };
            let (s, d) = (r.reals(nspec), r.reals(nspec));
            let llws = r.u32s(nspec);
            calls.push(Sin4Call { point, a, cg, k, out, s, d, llws });
        }
        Self {
            ints, reals, sswellf, ssdsc, sig, sig2, dden, dden2, ecos, esin, th, dsip, fwtable, taut,
            tauhft, tauhft2, satindices, satweights, cumulw, iktab, dcki, qbi, calls,
        }
    }

    pub fn params(&self) -> Sin4Params {
        let (i, f) = (&self.ints, &self.reals);
        let mut p = Sin4Params {
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            bbeta: f[0],
            zzwnd: f[1],
            aalpha: f[2],
            zzalp: f[3],
            ttauwshelter: f[4],
            ssinthp: f[5],
            zz0rat: f[6],
            dth: f[7],
            delust: f[19],
            deltail: f[20],
            delalp: f[23],
            delab: f[24],
            ..Default::default()
        };
        p.sswellf.copy_from_slice(&self.sswellf);
        p
    }
}

/// One `W3SPR4` call: its inputs and the reference's outputs.
pub struct Spr4Call {
    pub point: Spr4Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub llws: Vec<u32>,
    pub out: Vec<f32>,
}

pub struct Spr4Capture {
    pub params: Spr4Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub taut: Vec<f32>,
    pub calls: Vec<Spr4Call>,
}

impl Spr4Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SPR4");
        let i = r.ints(3);
        let f = r.reals(10);
        let params = Spr4Params {
            cumsigp: 0.,
            ww3_gpu: 0,
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            wwnmeanp: f[0],
            wwnmeanptail: f[1],
            fte: f[2],
            ftf: f[3],
            sstxftftail: f[4],
            sstxftwn: f[5],
            zzwnd: f[6],
            aalpha: f[7],
            deltauw: f[8],
            delu: f[9],
        };
        let (sig, dden, ecos, esin) = (r.table_r().data, r.table_r().data, r.table_r().data, r.table_r().data);
        let taut = r.table_r().data;
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let s = r.reals(6);
            let point =
                Spr4Point { u: s[0], udir: s[1], ustar: s[2], usdir: s[3], tauwx: s[4], tauwy: s[5] };
            let (a, cg, wn) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let llws = r.u32s(nspec);
            calls.push(Spr4Call { point, a, cg, wn, llws, out: r.reals(12) });
        }
        Self { params, sig, dden, ecos, esin, taut, calls }
    }
}

/// One `W3SRCE` call: its inputs and the reference's outputs. `out` holds USTAR USTDIR DTDYN FCUT TAUWX
/// TAUWY TAUOX TAUOY TAUWIX TAUWIY TAUWNX TAUWNY PHIAW CHARN TWS PHIOC PHIBBL TAUBBL(2) TAUICE(2) PHICE
/// TAUOCX TAUOCY WNMEAN, 25 in all. A "SRCB" file also holds `BEDFORM` in and out; an older "SRCE"
/// file leaves them, `D50` and `PSIC` at zero.
pub struct SrceCall {
    pub point: SrcePoint,
    pub bedform_in: [f32; 3],
    pub bedform: [f32; 3],
    pub spec: Vec<f32>,
    pub wn1: Vec<f32>,
    pub cg1: Vec<f32>,
    pub spec_out: Vec<f32>,
    pub out: Vec<f32>,
    pub whitecap: Vec<f32>,
}

pub struct SrceCapture {
    pub ints: Vec<i32>,
    pub reals: Vec<f32>,
    pub icescales: Vec<f32>,
    pub calls: Vec<SrceCall>,
}

impl SrceCapture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        let srcb = &r.b[..4] == b"SRCB";
        assert!(srcb || &r.b[..4] == b"SRCE", "{path}");
        // "SRCB" adds the build's BT switch, 1 or 4; an "SRCE" file is from a BT1 build.
        let mut ints = r.ints(if srcb { 6 } else { 5 });
        if !srcb {
            ints.push(1);
        }
        let reals = r.reals(19);
        let icescales = r.table_r().data;
        let (nk, nspec) = (ints[0] as usize, ints[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let i = r.ints(2);
            let f = r.reals(if srcb { 11 } else { 9 });
            let bedform_in = if srcb { r.reals(3) } else { vec![0.; 3] };
            let point = SrcePoint {
                reflection: Default::default(),
                ice_coef: [0.; 2],
                srce_call: i[0],
                it: i[1],
                d_inp: f[0],
                u10abs: f[1],
                u10dir: f[2],
                ustar: f[3],
                ustdir: f[4],
                ice: f[5],
                dtg: f[6],
                dair: f[7],
                coef: f[8],
                d50: f.get(9).copied().unwrap_or(0.),
                psic: f.get(10).copied().unwrap_or(0.),
            };
            let (spec, wn1, cg1) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let spec_out = r.reals(nspec);
            let out = r.reals(25);
            let whitecap = r.reals(4);
            let bedform = if srcb { r.reals(3) } else { vec![0.; 3] };
            calls.push(SrceCall {
                point,
                bedform_in: [bedform_in[0], bedform_in[1], bedform_in[2]],
                bedform: [bedform[0], bedform[1], bedform[2]],
                spec,
                wn1,
                cg1,
                spec_out,
                out,
                whitecap,
            });
        }
        Self { ints, reals, icescales, calls }
    }

    pub fn params(&self, snl: Snl1Params, sds: Sds4Params, sin: Sin4Params, spr: Spr4Params) -> SrceParams {
        let (i, f) = (&self.ints, &self.reals);
        let mut p = SrceParams {
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            fdonly: i[3] as u32,
            inflags2_4: i[4] as u32,
            btopt: i[5],
            dmin: f[0],
            dtmax: f[1],
            dtmin: f[2],
            facti1: f[3],
            facti2: f[4],
            fachfa: f[5],
            facp: f[6],
            xflt: f[7],
            xrel: f[8],
            fhmax: f[9],
            ffxfm: f[10],
            ffxpm: f[11],
            ffxfa: f[12],
            slnc1: f[13],
            fspm: f[14],
            fshf: f[15],
            sbtc1: f[16],
            sdbc1: f[17],
            sdbc2: f[18],
            snl,
            sds,
            sin,
            spr,
            ..Default::default()
        };
        p.icescales.copy_from_slice(&self.icescales);
        p
    }
}

/// One `W3SBT4` call of `regtests/capture/sbt4.py`: its inputs and the reference's outputs.
pub struct Sbt4Call {
    pub point: ww3_kernels::sbt4::Sbt4Point,
    pub bedform_in: [f32; 3],
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
    pub taubbl: [f32; 2],
    pub bedform: [f32; 3],
    /// `DELXERF` and `ERFTABLE(0:SIZEERFTABLE)` as this call left them.
    pub delxerf: f32,
    pub erftable: Vec<f32>,
}

/// A `W3SBT4` capture. `params.delxerf` is the reference's; `erftable` is the first call's.
pub struct Sbt4Capture {
    pub params: ww3_kernels::sbt4::Sbt4Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub fwtable: Vec<f32>,
    pub calls: Vec<Sbt4Call>,
}

impl Sbt4Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SBT4", "{path}");
        let h = r.ints(3);
        let (nk, nth, nspec) = (h[0], h[1], h[2]);
        let delab = r.reals(1)[0];
        let sbtcx = r.table_r().data;
        let (sig, dden, ecos, esin) = (r.table_r().data, r.table_r().data, r.table_r().data, r.table_r().data);
        let fwtable = r.reals(301);
        let (nk_, ns) = (nk as usize, nspec as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(6);
            let (a, cg, wn) = (r.reals(ns), r.reals(nk_), r.reals(nk_));
            let (s, d) = (r.reals(ns), r.reals(ns));
            let o = r.reals(5);
            let delxerf = r.reals(1)[0];
            let erftable = r.reals(301);
            calls.push(Sbt4Call {
                point: ww3_kernels::sbt4::Sbt4Point { depth: v[0], d50: v[1], psic: v[2] },
                bedform_in: [v[3], v[4], v[5]],
                a,
                cg,
                wn,
                s,
                d,
                taubbl: [o[0], o[1]],
                bedform: [o[2], o[3], o[4]],
                delxerf,
                erftable,
            });
        }
        let mut sx = [0.0f32; 10];
        sx.copy_from_slice(&sbtcx[..10]);
        let delxerf = calls.first().map_or(0., |c| c.delxerf);
        let params = ww3_kernels::sbt4::Sbt4Params { ww3_gpu: 0, nk, nth, sbtcx: sx, delab, delxerf };
        Sbt4Capture { params, sig, dden, ecos, esin, fwtable, calls }
    }
}

/// One `W3SIN3` call of `regtests/capture/sin3.py`: its inputs and the reference's outputs.
pub struct Sin3Call {
    pub point: ww3_kernels::sin3::Sin3Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub k: Vec<f32>,
    pub out: ww3_kernels::sin3::Sin3Out,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
    pub llws: Vec<u32>,
}

/// A `W3SIN3` capture: the module tables as `INSIN3` left them, then the calls.
pub struct Sin3Capture {
    pub params: ww3_kernels::sin3::Sin3Params,
    pub sig: Vec<f32>,
    pub sig2: Vec<f32>,
    pub dden2: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    /// `TAUHFT(0:100,0:200)`, 101 * 201 values.
    pub tauhft: Vec<f32>,
    pub calls: Vec<Sin3Call>,
}

impl Sin3Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIN3", "{path}");
        let h = r.ints(3);
        let f = r.reals(7);
        let sswellf = r.table_r().data;
        let (sig, sig2, dden2) = (r.table_r().data, r.table_r().data, r.table_r().data);
        let (ecos, esin) = (r.table_r().data, r.table_r().data);
        let tauhft = r.reals(101 * 201);
        let (nk, nspec) = (h[0] as usize, h[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(4);
            let point = ww3_kernels::sin3::Sin3Point { ustar: v[0], drat: v[1], usdir: v[2], z0: v[3] };
            let (a, cg, k) = (r.reals(nspec), r.reals(nk), r.reals(nspec));
            let o = r.reals(4);
            let out = ww3_kernels::sin3::Sin3Out { tauwx: o[0], tauwy: o[1], tauwnx: o[2], tauwny: o[3], reach: 0 };
            let (s, d) = (r.reals(nspec), r.reals(nspec));
            let llws = r.u32s(nspec);
            calls.push(Sin3Call { point, a, cg, k, out, s, d, llws });
        }
        let params = ww3_kernels::sin3::Sin3Params {
            nk: h[0],
            nth: h[1],
            nspec: h[2],
            bbeta: f[0],
            aalpha: f[1],
            zzalp: f[2],
            ssinthp: f[3],
            dth: f[4],
            delust: f[5],
            delalp: f[6],
            sswellf1: sswellf[0],
        };
        Sin3Capture { params, sig, sig2, dden2, ecos, esin, tauhft, calls }
    }
}

/// One `W3SPR3` call of `regtests/capture/spr3.py`: its inputs and the reference's outputs.
pub struct Spr3Call {
    pub point: ww3_kernels::spr3::Spr3Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub llws: Vec<u32>,
    /// EMEAN FMEAN FMEANS WNMEAN AMAX USTAR USDIR CD Z0 CHARN FMEANWS
    pub out: Vec<f32>,
}

/// A `W3SPR3` capture from a build with ST3. `taut` is the reference's `TAUT(0:200,0:200)`.
pub struct Spr3Capture {
    pub params: ww3_kernels::spr3::Spr3Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub taut: Vec<f32>,
    pub calls: Vec<Spr3Call>,
}

impl Spr3Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SPR3", "{path}");
        let i = r.ints(3);
        let f = r.reals(10);
        let params = ww3_kernels::spr3::Spr3Params {
            nk: i[0],
            nth: i[1],
            nspec: i[2],
            wwnmeanp: f[0],
            wwnmeanptail: f[1],
            fte: f[2],
            sstxftf: f[3],
            sstxftftail: f[4],
            sstxftwn: f[5],
            zzwnd: f[6],
            aalpha: f[7],
            deltauw: f[8],
            delu: f[9],
        };
        let (sig, dden) = (r.table_r().data, r.table_r().data);
        let taut = r.table_r().data;
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let s = r.reals(6);
            let point = ww3_kernels::spr3::Spr3Point {
                u: s[0],
                udir: s[1],
                ustar: s[2],
                usdir: s[3],
                tauwx: s[4],
                tauwy: s[5],
            };
            let (a, cg, wn) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let llws = r.u32s(nspec);
            calls.push(Spr3Call { point, a, cg, wn, llws, out: r.reals(11) });
        }
        Self { params, sig, dden, taut, calls }
    }
}

/// One `W3SIC1` call of `regtests/capture/sic1.py`: its inputs and the reference's outputs.
pub struct Sic1Call {
    /// `ICEP1(IX,IY)`, read from the input field at the call.
    pub icecoef1: f32,
    pub depth: f32,
    pub ix: i32,
    pub iy: i32,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SIC1` capture.
pub struct Sic1Capture {
    pub params: ww3_kernels::sic1::Sic1Params,
    /// `INFLAGS2(-7)` when the capture began: `W3SIC1` stops without it.
    pub inflags2_m7: bool,
    pub mapwn: Vec<i32>,
    pub calls: Vec<Sic1Call>,
}

impl Sic1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIC1", "{path}");
        let h = r.ints(4);
        let (nk, nspec) = (h[0] as usize, h[2] as usize);
        let mapwn = r.table_i().data;
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(2);
            let i = r.ints(2);
            let (a, cg) = (r.reals(nspec), r.reals(nk));
            let (s, d) = (r.reals(nspec), r.reals(nspec));
            calls.push(Sic1Call { icecoef1: v[0], depth: v[1], ix: i[0], iy: i[1], a, cg, s, d });
        }
        let params = ww3_kernels::sic1::Sic1Params { nk: h[0], nth: h[1] };
        Sic1Capture { params, inflags2_m7: h[3] != 0, mapwn, calls }
    }
}

/// One `W3SIS1` call of `regtests/capture/sis1.py`: its inputs and the reference's output.
pub struct Sis1Call {
    pub point: ww3_kernels::sis1::Sis1Point,
    pub a: Vec<f32>,
    pub s: Vec<f32>,
}

/// A `W3SIS1` capture.
pub struct Sis1Capture {
    pub params: ww3_kernels::sis1::Sis1Params,
    pub calls: Vec<Sis1Call>,
}

impl Sis1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIS1", "{path}");
        let h = r.ints(3);
        let ns = h[2] as usize;
        let o = r.reals(3);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let ice = r.reals(1)[0];
            let a = r.reals(ns);
            let s = r.reals(ns);
            calls.push(Sis1Call { point: ww3_kernels::sis1::Sis1Point { ice }, a, s });
        }
        let params = ww3_kernels::sis1::Sis1Params { nk: h[0], nth: h[1], dtmin: o[0], is1c1: o[1], is1c2: o[2] };
        Sis1Capture { params, calls }
    }
}

/// One `W3SDS3` call of `regtests/capture/sds3.py`: its inputs and the reference's outputs.
pub struct Sds3Call {
    pub point: ww3_kernels::sds3::Sds3Point,
    pub a: Vec<f32>,
    pub k: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SDS3` capture.
pub struct Sds3Capture {
    pub params: ww3_kernels::sds3::Sds3Params,
    pub calls: Vec<Sds3Call>,
}

impl Sds3Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SDS3", "{path}");
        let h = r.ints(2);
        let f = r.reals(3);
        let (nk, ns) = (h[0] as usize, (h[0] * h[1]) as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(3);
            let (a, k) = (r.reals(ns), r.reals(nk));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Sds3Call {
                point: ww3_kernels::sds3::Sds3Point { emean: v[0], fmean: v[1], wnmean: v[2] },
                a,
                k,
                s,
                d,
            });
        }
        let params = ww3_kernels::sds3::Sds3Params { nk: h[0], nth: h[1], ssdsc1: f[0], ddelta1: f[1], ddelta2: f[2] };
        Sds3Capture { params, calls }
    }
}

/// One `W3FLX1` call of `regtests/capture/flx1.py`: its inputs and the reference's results.
pub struct Flx1Call {
    pub input: ww3_kernels::flx1::Flx1In,
    /// `UST`, `USTD`, `Z0`, `CD`.
    pub out: [f32; 4],
}

/// A `W3FLX1` capture.
pub struct Flx1Capture {
    pub calls: Vec<Flx1Call>,
}

impl Flx1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"FLX1", "{path}");
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(7);
            calls.push(Flx1Call {
                input: ww3_kernels::flx1::Flx1In { zwnd: v[0], u10: v[1], u10d: v[2] },
                out: [v[3], v[4], v[5], v[6]],
            });
        }
        Flx1Capture { calls }
    }
}

/// One `W3SPR1` call of `regtests/capture/spr1.py`: its inputs and the reference's outputs.
pub struct Spr1Call {
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub out: ww3_kernels::spr1::Spr1Out,
}

/// A `W3SPR1` capture.
pub struct Spr1Capture {
    pub params: ww3_kernels::spr1::Spr1Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub calls: Vec<Spr1Call>,
}

impl Spr1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SPR1", "{path}");
        let i = r.ints(3);
        let f = r.reals(3);
        let (sig, dden) = (r.table_r().data, r.table_r().data);
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let (a, cg, wn) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let o = r.reals(4);
            let out = ww3_kernels::spr1::Spr1Out { emean: o[0], fmean: o[1], wnmean: o[2], amax: o[3] };
            calls.push(Spr1Call { a, cg, wn, out });
        }
        let params = ww3_kernels::spr1::Spr1Params { nk: i[0], nth: i[1], fte: f[0], ftf: f[1], ftwn: f[2] };
        Spr1Capture { params, sig, dden, calls }
    }
}

/// One `W3SIN1` call of `regtests/capture/sin1.py`: its inputs and the reference's outputs.
pub struct Sin1Call {
    pub point: ww3_kernels::sin1::Sin1Point,
    pub a: Vec<f32>,
    pub k: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SIN1` capture.
pub struct Sin1Capture {
    pub params: ww3_kernels::sin1::Sin1Params,
    pub sig2: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub calls: Vec<Sin1Call>,
}

impl Sin1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIN1", "{path}");
        let h = r.ints(3);
        let (nk, nth, nspec) = (h[0], h[1], h[2]);
        let sinc1 = r.reals(1)[0];
        let (sig2, ecos, esin) = (r.table_r().data, r.table_r().data, r.table_r().data);
        let ns = nspec as usize;
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(2);
            let (a, k) = (r.reals(ns), r.reals(ns));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Sin1Call { point: ww3_kernels::sin1::Sin1Point { ustar: v[0], usdir: v[1] }, a, k, s, d });
        }
        let params = ww3_kernels::sin1::Sin1Params { nk, nth, nspec, sinc1 };
        Sin1Capture { params, sig2, ecos, esin, calls }
    }
}

/// What `regtests/capture/insin3.py` records when `INSIN3` returns: its inputs from `W3GDATMD`, then
/// the module variables it set.
pub struct Insin3Capture {
    pub nk: i32,
    /// `ZZWND AALPHA BBETA ZZALP ZZ0MAX SIG(NK)`, then `DELTAUW DELU DELUST DELALP`.
    pub reals: Vec<f32>,
    pub taut: Vec<f32>,
    pub tauhft: Vec<f32>,
}

impl Insin3Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"IN3 ");
        let nk = r.ints(1)[0];
        let reals = r.reals(10);
        let taut = r.reals(201 * 201);
        let tauhft = r.reals(101 * 201);
        assert_eq!(r.p, r.b.len());
        Self { nk, reals, taut, tauhft }
    }
}

/// One `W3SDS1` call of `regtests/capture/sds1.py`: its inputs and the reference's outputs.
pub struct Sds1Call {
    pub point: ww3_kernels::sds1::Sds1Point,
    pub a: Vec<f32>,
    pub k: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SDS1` capture.
pub struct Sds1Capture {
    pub params: ww3_kernels::sds1::Sds1Params,
    pub calls: Vec<Sds1Call>,
}

impl Sds1Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SDS1", "{path}");
        let h = r.ints(2);
        let sdsc1 = r.reals(1)[0];
        let ns = (h[0] * h[1]) as usize;
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let m = r.reals(3);
            let (a, k) = (r.reals(ns), r.reals(ns));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Sds1Call {
                point: ww3_kernels::sds1::Sds1Point { emean: m[0], fmean: m[1], wnmean: m[2] },
                a,
                k,
                s,
                d,
            });
        }
        Sds1Capture { params: ww3_kernels::sds1::Sds1Params { nk: h[0], nth: h[1], sdsc1 }, calls }
    }
}

/// One `W3SIN6` call of `regtests/capture/sin6.py`: its inputs and the reference's outputs.
pub struct Sin6Call {
    pub point: ww3_kernels::sin6::Sin6Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn2: Vec<f32>,
    pub out: ww3_kernels::sin6::Sin6Out,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SIN6` capture: what the module reads from `W3GDATMD`, then the calls.
pub struct Sin6Capture {
    pub params: ww3_kernels::sin6::Sin6Params,
    pub sig2: Vec<f32>,
    pub dden2: Vec<f32>,
    pub ecos: Vec<f32>,
    pub esin: Vec<f32>,
    pub calls: Vec<Sin6Call>,
}

impl Sin6Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SIN6", "{path}");
        let h = r.ints(3);
        let f = r.reals(4);
        let (sig2, dden2) = (r.table_r().data, r.table_r().data);
        let (ecos, esin) = (r.table_r().data, r.table_r().data);
        let (nk, nspec) = (h[0] as usize, h[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(5);
            let point = ww3_kernels::sin6::Sin6Point { uabs: v[0], ustar: v[1], usdir: v[2], cd: v[3], dair: v[4] };
            let (a, cg, wn2) = (r.reals(nspec), r.reals(nk), r.reals(nspec));
            let o = r.reals(4);
            let out = ww3_kernels::sin6::Sin6Out { tauwx: o[0], tauwy: o[1], tauwnx: o[2], tauwny: o[3], iters: 0, reach: 0 };
            let (s, d) = (r.reals(nspec), r.reals(nspec));
            calls.push(Sin6Call { point, a, cg, wn2, out, s, d });
        }
        let params = ww3_kernels::sin6::Sin6Params {
            ww3_gpu: 0,
            nk: h[0],
            nth: h[1],
            nspec: h[2],
            dth: f[0],
            xfr: f[1],
            sin6a0: f[2],
            sin6ws: f[3],
        };
        Sin6Capture { params, sig2, dden2, ecos, esin, calls }
    }
}

/// One `W3SDS6` call of `regtests/capture/sds6.py`: its inputs and the reference's outputs.
pub struct Sds6Call {
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SDS6` capture: the scalars, `SIG2(NSPEC)` and `DSII(NK)` once, then the calls.
pub struct Sds6Capture {
    pub params: ww3_kernels::sds6::Sds6Params,
    pub sig2: Vec<f32>,
    pub dsii: Vec<f32>,
    pub calls: Vec<Sds6Call>,
}

impl Sds6Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SDS6", "{path}");
        let h = r.ints(5);
        let f = r.reals(4);
        let sig2_n = r.ints(2)[1] as usize;
        let sig2 = r.reals(sig2_n);
        let dsii_n = r.ints(2)[1] as usize;
        let dsii = r.reals(dsii_n);
        let (nk, ns) = (h[0] as usize, (h[0] * h[1]) as usize);
        assert!(sig2.len() >= ns && dsii.len() >= nk, "{path}: tables");
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let (a, cg, wn) = (r.reals(ns), r.reals(nk), r.reals(nk));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Sds6Call { a, cg, wn, s, d });
        }
        let params = ww3_kernels::sds6::Sds6Params {
            nk: h[0],
            nth: h[1],
            sds6et: h[2],
            sds6p1: h[3],
            sds6p2: h[4],
            sds6a1: f[0],
            sds6a2: f[1],
            dth: f[2],
            xfr: f[3],
        };
        Sds6Capture { params, sig2, dsii, calls }
    }
}

/// One `W3FLX2` call of `regtests/capture/flx2.py`: its inputs and the reference's results.
pub struct Flx2Call {
    pub input: ww3_kernels::flx2::Flx2In,
    /// `UST`, `USTD`, `Z0`, `CD`.
    pub out: [f32; 4],
}

/// A `W3FLX2` capture: the grid's `NITTIN` and `CINXSI`, `W3DISPMD`'s `DSIE`, `N1MAX` and `EWN1`, then calls.
pub struct Flx2Capture {
    pub params: ww3_kernels::flx2::Flx2Params,
    pub ewn1: Vec<f32>,
    pub calls: Vec<Flx2Call>,
}

impl Flx2Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"FLX2", "{path}");
        let nittin = r.ints(1)[0];
        let real = r.reals(2);
        let n1max = r.ints(1)[0];
        let ewn1 = r.reals(ww3_kernels::flx2::EWN1_LEN);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(10);
            calls.push(Flx2Call {
                input: ww3_kernels::flx2::Flx2In { zwind: v[0], depth: v[1], fp: v[2], u: v[3], udir: v[4], ust: v[5] },
                out: [v[6], v[7], v[8], v[9]],
            });
        }
        let params = ww3_kernels::flx2::Flx2Params { nittin, n1max, cinxsi: real[0], dsie: real[1] };
        Flx2Capture { params, ewn1, calls }
    }
}

/// One `W3FLX4` call of `regtests/capture/flx4.py`: its inputs and the reference's results.
pub struct Flx4Call {
    pub input: ww3_kernels::flx4::Flx4In,
    /// `UST`, `USTD`, `Z0`, `CD`.
    pub out: [f32; 4],
}

/// A `W3FLX4` capture.
pub struct Flx4Capture {
    pub calls: Vec<Flx4Call>,
}

impl Flx4Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"FLX4", "{path}");
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(8);
            calls.push(Flx4Call {
                input: ww3_kernels::flx4::Flx4In { zwnd: v[0], u10: v[1], u10d: v[2], flx4a0: v[3] },
                out: [v[4], v[5], v[6], v[7]],
            });
        }
        Flx4Capture { calls }
    }
}

/// One `W3SPR2` call of `regtests/capture/spr2.py`: its inputs and the reference's outputs.
pub struct Spr2Call {
    pub point: ww3_kernels::spr2::Spr2Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub out: ww3_kernels::spr2::Spr2Out,
    pub alfa: Vec<f32>,
}

/// A `W3SPR2` capture from a build with ST2.
pub struct Spr2Capture {
    pub params: ww3_kernels::spr2::Spr2Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub calls: Vec<Spr2Call>,
}

impl Spr2Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SPR2", "{path}");
        let i = r.ints(3);
        let f = r.reals(4);
        let (sig, dden) = (r.table_r().data, r.table_r().data);
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let s = r.reals(4);
            let point = ww3_kernels::spr2::Spr2Point { depth: s[0], fpi: s[1], u: s[2], ustar: s[3] };
            let (a, cg, wn) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let o = r.reals(5);
            let out = ww3_kernels::spr2::Spr2Out { emean: o[0], fmean: o[1], wnmean: o[2], amax: o[3], fp: o[4] };
            let alfa = r.reals(nk);
            calls.push(Spr2Call { point, a, cg, wn, out, alfa });
        }
        let params = ww3_kernels::spr2::Spr2Params { nk: i[0], nth: i[1], dth: f[0], fte: f[1], ftf: f[2], ftwn: f[3] };
        Spr2Capture { params, sig, dden, calls }
    }
}

/// One `W3SWL6` call of `regtests/capture/swl6.py`: its inputs and the reference's outputs.
pub struct Swl6Call {
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SWL6` capture. `sig` is `SIG(1:NK)` and `dden` is `DDEN(1:NK)`.
pub struct Swl6Capture {
    pub params: ww3_kernels::swl6::Swl6Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub calls: Vec<Swl6Call>,
}

impl Swl6Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SWL6", "{path}");
        let h = r.ints(3);
        let f = r.reals(2);
        let sig_full = r.table_r().data;
        let dden = r.table_r().data;
        let (nk, ns) = (h[0] as usize, (h[0] * h[1]) as usize);
        // `SIG(0:NK+1)`: the first entry is `SIG(0)`.
        let sig = sig_full[1..=nk].to_vec();
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let (a, cg, wn) = (r.reals(ns), r.reals(nk), r.reals(nk));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Swl6Call { a, cg, wn, s, d });
        }
        let params = ww3_kernels::swl6::Swl6Params { nk: h[0], nth: h[1], dth: f[0], swl6b1: f[1], swl6cstb1: h[2] };
        Swl6Capture { params, sig, dden, calls }
    }
}

/// One `W3SDS2` call of `regtests/capture/sds2.py`: its inputs and the reference's outputs.
pub struct Sds2Call {
    pub point: ww3_kernels::sds2::Sds2Point,
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub k: Vec<f32>,
    pub alfa: Vec<f32>,
    pub s: Vec<f32>,
    pub d: Vec<f32>,
}

/// A `W3SDS2` capture: the scalars of `W3GDATMD`, `SIG(0:NK+1)` and `DDEN(NK)`, then the calls.
pub struct Sds2Capture {
    pub params: ww3_kernels::sds2::Sds2Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub calls: Vec<Sds2Call>,
}

impl Sds2Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SDS2", "{path}");
        let h = r.ints(2);
        let f = r.reals(16);
        let (sig, dden) = (r.table_r().data, r.table_r().data);
        let (nk, ns) = (h[0] as usize, (h[0] * h[1]) as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(2);
            let (a, cg, k, alfa) = (r.reals(ns), r.reals(nk), r.reals(nk), r.reals(nk));
            let (s, d) = (r.reals(ns), r.reals(ns));
            calls.push(Sds2Call {
                point: ww3_kernels::sds2::Sds2Point { fpi: v[0], ustar: v[1] },
                a,
                cg,
                k,
                alfa,
                s,
                d,
            });
        }
        let params = ww3_kernels::sds2::Sds2Params {
            nk: h[0],
            nth: h[1],
            fte: f[0],
            dth: f[1],
            fpimin: f[2],
            facti1: f[3],
            facti2: f[4],
            xfh: f[5],
            xf1: f[6],
            xf2: f[7],
            sdsaln: f[8],
            cdsa0: f[9],
            cdsa1: f[10],
            cdsa2: f[11],
            cdsb0: f[12],
            cdsb1: f[13],
            cdsb2: f[14],
            cdsb3: f[15],
        };
        Sds2Capture { params, sig, dden, calls }
    }
}

/// One `W3SPR6` call of `regtests/capture/spr6.py`: its inputs and the reference's outputs.
pub struct Spr6Call {
    pub a: Vec<f32>,
    pub cg: Vec<f32>,
    pub wn: Vec<f32>,
    pub out: ww3_kernels::spr6::Spr6Out,
}

/// A `W3SPR6` capture from a build with ST6.
pub struct Spr6Capture {
    pub params: ww3_kernels::spr6::Spr6Params,
    pub sig: Vec<f32>,
    pub dden: Vec<f32>,
    pub dsii: Vec<f32>,
    pub calls: Vec<Spr6Call>,
}

impl Spr6Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"SPR6", "{path}");
        let i = r.ints(3);
        let f = r.reals(4);
        let (sig, dden, dsii) = (r.table_r().data, r.table_r().data, r.table_r().data);
        let (nk, nspec) = (i[0] as usize, i[2] as usize);
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let (a, cg, wn) = (r.reals(nspec), r.reals(nk), r.reals(nk));
            let o = r.reals(5);
            let out = ww3_kernels::spr6::Spr6Out { emean: o[0], fmean: o[1], wnmean: o[2], amax: o[3], fp: o[4] };
            calls.push(Spr6Call { a, cg, wn, out });
        }
        let params =
            ww3_kernels::spr6::Spr6Params { nk: i[0], nth: i[1], dth: f[0], fte: f[1], ftf: f[2], ftwn: f[3] };
        Spr6Capture { params, sig, dden, dsii, calls }
    }
}

/// One `W3FLX3` call of `regtests/capture/flx3.py`: its inputs and the reference's results.
pub struct Flx3Call {
    pub input: ww3_kernels::flx3::Flx3In,
    /// `UST`, `USTD`, `Z0`, `CD`.
    pub out: [f32; 4],
}

/// A `W3FLX3` capture: what the routine reads from `W3GDATMD` and `W3DISPMD`, then the calls.
pub struct Flx3Capture {
    pub params: ww3_kernels::flx3::Flx3Params,
    /// `EWN1(0:121)`.
    pub ewn1: Vec<f32>,
    pub calls: Vec<Flx3Call>,
}

impl Flx3Capture {
    pub fn read(path: &str) -> Self {
        let mut r = Reader { b: std::fs::read(path).unwrap(), p: 4 };
        assert_eq!(&r.b[..4], b"FLX3", "{path}");
        let h = r.ints(3);
        let f = r.reals(3);
        let ewn1 = r.reals(122);
        let params = ww3_kernels::flx3::Flx3Params {
            nittin: h[0],
            cap_id: h[1],
            n1max: h[2],
            cinxsi: f[0],
            cd_max: f[1],
            dsie: f[2],
        };
        let mut calls = Vec::new();
        while r.p < r.b.len() {
            let v = r.reals(10);
            calls.push(Flx3Call {
                input: ww3_kernels::flx3::Flx3In { zwind: v[0], depth: v[1], fp: v[2], u: v[3], udir: v[4], ust: v[5] },
                out: [v[6], v[7], v[8], v[9]],
            });
        }
        Flx3Capture { params, ewn1, calls }
    }
}
