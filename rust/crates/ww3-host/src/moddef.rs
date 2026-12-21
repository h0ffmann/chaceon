// SPDX-License-Identifier: MPL-2.0
//! `mod_def.ww3`, as `W3IOGR` reads it (`model/src/w3iogrmd.F90`), for `switch_chaceon_shrd`. The record
//! layout changes with the switches, so a file from another build fails the length checks here.
//! WW3's CMake builds with `ENDIANNESS='big_endian'`, so records and data are big-endian.

use crate::insnl1::insnl1;
use crate::insnl1::Snl1Tables;
use ww3_kernels::sds4::Sds4Params;
use ww3_kernels::sin4::{Sin4Params, Spr4Params};
use ww3_kernels::snl1::Snl1Params;
use ww3_kernels::srce::{SRCE_BT1, SrceParams, SrceTables};

/// Fortran unformatted records.
pub struct Records {
    b: Vec<u8>,
    p: usize,
}

impl Records {
    pub fn open(path: &str) -> Self {
        Self { b: std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}")), p: 0 }
    }

    /// The next record, or `None` at the end of the file.
    pub fn try_next(&mut self) -> Option<Rec<'_>> {
        if self.p >= self.b.len() { None } else { Some(self.next()) }
    }

    /// The next record's payload.
    pub fn next(&mut self) -> Rec<'_> {
        let n = i32::from_be_bytes(self.b[self.p..self.p + 4].try_into().unwrap());
        assert!(n >= 0, "record of {n} bytes: a split record is not implemented");
        let n = n as usize;
        let start = self.p + 4;
        let tail = i32::from_be_bytes(self.b[start + n..start + n + 4].try_into().unwrap());
        assert_eq!(tail as usize, n, "record markers differ");
        self.p = start + n + 4;
        Rec { b: &self.b[start..start + n], p: 0 }
    }
}

/// A cursor through one record.
pub struct Rec<'a> {
    b: &'a [u8],
    p: usize,
}

impl Rec<'_> {
    pub fn len(&self) -> usize {
        self.b.len()
    }
    pub fn is_empty(&self) -> bool {
        self.b.is_empty()
    }
    pub fn skip(&mut self, n: usize) {
        self.p += n;
    }
    pub fn i(&mut self) -> i32 {
        let v = i32::from_be_bytes(self.b[self.p..self.p + 4].try_into().unwrap());
        self.p += 4;
        v
    }
    pub fn f(&mut self) -> f32 {
        f32::from_bits(self.i() as u32)
    }
    pub fn d(&mut self) -> f64 {
        let v = f64::from_be_bytes(self.b[self.p..self.p + 8].try_into().unwrap());
        self.p += 8;
        v
    }
    /// Blanks at the end are Fortran's padding.
    pub fn text(&mut self, n: usize) -> String {
        let s = String::from_utf8_lossy(&self.b[self.p..self.p + n]).trim_end().to_string();
        self.p += n;
        s
    }
    pub fn fs(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.f()).collect()
    }
    pub fn is(&mut self, n: usize) -> Vec<i32> {
        (0..n).map(|_| self.i()).collect()
    }
    /// Every byte used: a wrong layout stops here, not later in the physics.
    pub fn done(&self, what: &str) {
        assert_eq!(self.p, self.b.len(), "{what}: record length differs from this build's layout");
    }
}

/// The grid: every field of `mod_def.ww3` this port reads.
#[derive(Default)]
pub struct ModDef {
    pub(crate) mesh: Option<crate::mesh::Mesh>,
    /// `IDSTR` and `VERGRD`, the 35 and 10 characters of the first record.
    pub idstr: String,
    pub vergrd: String,
    pub nbi: i32,
    pub nfbpo: i32,
    /// `FNAME0..6`, `FNAMEP`, `FNAMEG`, `FNAMEF`, `FNAMEI`: 30 characters each, in file order.
    pub fnames: Vec<String>,
    /// `NBO(0:NFBPO)` and `NBO2(0:NFBPO)`.
    pub nbo: Vec<i32>,
    pub nbo2: Vec<i32>,
    pub nx: i32,
    pub ny: i32,
    pub nsea: i32,
    pub nth: i32,
    pub nk: i32,
    pub gname: String,
    pub flagll: bool,
    pub iclose: i32,
    /// `XGRD`, `YGRD`, by `IXY`.
    pub xgrd: Vec<f32>,
    pub ygrd: Vec<f32>,
    pub gtype: i32,
    pub sx: f32,
    pub sy: f32,
    pub x0: f32,
    pub y0: f32,
    pub zb: Vec<f32>,
    /// `MAPSTA + 8*MAPST2`, `(NY,NX)`.
    pub maptmp: Vec<i32>,
    pub mapfs: Vec<i32>,
    pub mapsf: Vec<i32>,
    pub trflag: i32,
    pub trnx: Vec<f32>,
    pub trny: Vec<f32>,
    pub dtcfl: f32,
    pub dtcfli: f32,
    pub ctmax: f32,
    pub fice0: f32,
    pub ficen: f32,
    pub ficel: f32,
    pub pfmove: f32,
    pub flbpo: bool,
    /// `CLATS(0)`, `CLATIS(0)`, `CTHG0S(0)`: the three entries at index 0 that `W3DIMX` sets to 1.
    pub clat0: [f32; 3],
    pub clats: Vec<f32>,
    /// `CLATIS(1:NSEA)`.
    pub clatis: Vec<f32>,
    pub cthg0s: Vec<f32>,
    pub iicehmin: f32,
    pub iicehinit: f32,
    pub iicedisp: bool,
    /// `CALTYPE`, 8 characters.
    pub caltype: String,
    pub cmprtrck: bool,
    pub iicehfac: f32,
    /// In the order `W3IOGR` writes them: `IICEHDISP`, `IICEDDISP`, `IICEFDISP`.
    pub iicehdisp: f32,
    pub iiceddisp: f32,
    pub iicefdisp: f32,
    pub gridshift: f64,
    pub mapth: Vec<i32>,
    pub ussp_wn: Vec<f32>,
    pub xbpo: Vec<f32>,
    pub ybpo: Vec<f32>,
    /// `RDBPO(NBO(NFBPO),4)`, `IPBPO(NBO(NFBPO),4)` and `ISBPO(4*NBO(NFBPO))`.
    pub rdbpo: Vec<f32>,
    pub ipbpo: Vec<i32>,
    pub isbpo: Vec<i32>,
    pub ihmax: i32,
    pub hspmin: f32,
    pub wsmult: f32,
    pub wscut: f32,
    pub flcomb: bool,
    pub ptmeth: i32,
    pub ptfcut: f32,
    pub fxfm: f32,
    pub fxpm: f32,
    pub xft: f32,
    pub xfc: f32,
    pub facsd: f32,
    pub ffacberg: f32,
    pub zz0max: f32,
    pub sswellfpar: i32,
    pub ssinbr: f32,
    pub ssdscos: f32,
    pub sstxftf: f32,
    pub ssdsbrf1: f32,
    pub ssdsbrf2: f32,
    pub ssdsbck: f32,
    pub ssdsabk: f32,
    pub ssdspbk: f32,
    pub ssdsbint: f32,
    pub ssdshck: f32,
    pub fldry: bool,
    pub flbpi: bool,
    pub mapwn: Vec<i32>,
    pub noswll: i32,
    pub btbeta: f32,
    /// WW3@5123f40d model/src/w3iogrmd.F90:923. Absent at MetOcean 92e2cf66.
    pub ic_numerics: Option<bool>,
    pub st6: ww3_kernels::st6::Params,
    pub fld2: Option<(i32, [f32; 4])>,
    pub is1: Option<[f32; 2]>,
    pub ic4: Option<[f32; 2]>,
    pub ref1: Option<[f32; 10]>,
    pub rref: [i32; 4],
    pub reflc: Vec<[f32; 4]>,
    pub refld: Vec<[i32; 6]>,
    pub rwindc: Option<f32>,
    /// WW3@5123f40d model/src/w3iogrmd.F90:1540-1581, :1649-1651.
    pub sintailpar: Vec<f32>,
    pub capchnk: Vec<f32>,
    pub nl1_extra: Vec<i32>,
    pub stexu: f32,
    pub steyu: f32,
    pub stedu: f32,
    pub e3df: Vec<i32>,
    pub p2msf: Vec<i32>,
    pub us3df: Vec<i32>,
    pub usspf: Vec<i32>,
    pub dsii: Vec<f32>,
    pub ftwn: f32,
    pub fttr: f32,
    pub ftwl: f32,
    pub wdcg: f32,
    pub wdth: f32,
    pub dtmax: f32,
    pub dtmin: f32,
    pub dmin: f32,
    pub flcx: bool,
    pub flcy: bool,
    pub flcth: bool,
    pub flck: bool,
    pub flsou: bool,
    pub icescales: Vec<f32>,
    pub dth: f32,
    pub th: Vec<f32>,
    pub esin: Vec<f32>,
    pub ecos: Vec<f32>,
    pub es2: Vec<f32>,
    pub esc: Vec<f32>,
    pub ec2: Vec<f32>,
    pub xfr: f32,
    pub fr1: f32,
    pub sig: Vec<f32>,
    pub sig2: Vec<f32>,
    pub dsip: Vec<f32>,
    pub dden: Vec<f32>,
    pub dden2: Vec<f32>,
    pub fte: f32,
    pub ftf: f32,
    pub facti1: f32,
    pub facti2: f32,
    pub fachfa: f32,
    pub fachfe: f32,
    pub facp: f32,
    pub xrel: f32,
    pub xflt: f32,
    pub fhmax: f32,
    pub delab: f32,
    pub fwtable: Vec<f32>,
    pub slnc1: f32,
    pub fspm: f32,
    pub fshf: f32,
    pub zzwnd: f32,
    pub aalpha: f32,
    pub bbeta: f32,
    pub ssinthp: f32,
    pub zzalp: f32,
    pub ttauwshelter: f32,
    pub sswellf: Vec<f32>,
    pub zz0rat: f32,
    pub ssdsc: Vec<f32>,
    pub ssdsiso: i32,
    pub ssdsbr: f32,
    pub ssdsbt: f32,
    pub ssdsbm: Vec<f32>,
    pub ssdsp: f32,
    pub ssdsdth: f32,
    pub wwnmeanp: f32,
    pub wwnmeanptail: f32,
    pub sstxftftail: f32,
    pub sstxftwn: f32,
    pub ssdsbrfdf: i32,
    pub ffxpm: f32,
    pub ffxfm: f32,
    pub ffxfa: f32,
    pub delust: f32,
    pub deltail: f32,
    pub deltauw: f32,
    pub delu: f32,
    pub delalp: f32,
    pub taut: Vec<f32>,
    pub tauhft: Vec<f32>,
    pub tauhft2: Vec<f32>,
    pub iktab: Vec<i32>,
    pub dcki: Vec<f32>,
    pub qbi: Vec<f32>,
    pub satindices: Vec<i32>,
    pub satweights: Vec<f32>,
    pub sat_n: i32,
    pub dikcumul: i32,
    pub cumulw: Vec<f32>,
    pub snlc1: f32,
    pub lam: f32,
    pub kdcon: f32,
    pub kdmn: f32,
    pub snls1: f32,
    pub snls2: f32,
    pub snls3: f32,
    pub sbtc1: f32,
    pub sbtcx: [f32; 10],
    pub sed_d50: Vec<f32>,
    pub sed_psic: Vec<f32>,
    pub erftable: Vec<f32>,
    pub sdbc1: f32,
    pub sdbc2: f32,
    pub fdonly: bool,
    pub aaircmin: f32,
    pub aairgb: f32,
}

pub const NKHS: usize = 2000;
pub const NKD: usize = 1300;
pub const NDTAB: usize = 2000;

impl ModDef {
    /// WW3@5123f40d model/src/w3iogrmd.F90:91. The two grids have different
    /// ST4 records, restart dates and gridded output field counts.
    pub fn is_ww3_gpu(&self) -> bool {
        let fork = self.vergrd == "2024-11-25";
        assert!(!fork || ww3_kernels::mvec::AVAILABLE,
            "rebuild with CHACEON_LIBMVEC pointing to ww3-gpu's x86-64 glibc 2.44 libmvec.so.1");
        fork
    }

    pub fn read(path: &str) -> Self {
        Self::read_grid(path, false)
    }

    pub(crate) fn read_model(path: &str) -> Self {
        Self::read_grid(path, true)
    }

    fn read_grid(path: &str, allow_mesh: bool) -> Self {
        let mut r = Records::open(path);
        let mut m = ModDef::default();

        let mut c = r.next();
        m.idstr = c.text(35);
        m.vergrd = c.text(10);
        (m.nx, m.ny, m.nsea, m.nth, m.nk) = (c.i(), c.i(), c.i(), c.i(), c.i());
        (m.nbi, m.nfbpo) = (c.i(), c.i());
        m.gname = c.text(30);
        for _ in 0..11 {
            m.fnames.push(c.text(30));
        }
        c.done("IDSTR");
        let (nx, ny, nsea) = (m.nx as usize, m.ny as usize, m.nsea as usize);
        let (nth, nk) = (m.nth as usize, m.nk as usize);
        let nspec = nth * nk;
        let nfull = nspec + nth;

        let mut c = r.next();
        let nb = m.nfbpo as usize + 1;
        m.nbo = c.is(nb);
        m.nbo2 = c.is(nb);
        c.done("NBO");
        let mut c = r.next();
        let gtype = c.i();
        m.flagll = c.i() != 0;
        m.iclose = c.i();
        assert!((1..=3).contains(&gtype), "unknown grid type {gtype}");
        m.gtype = gtype;
        c.done("GTYPE");

        let mut c = r.next();
        if gtype == 1 {
            (m.sx, m.sy, m.x0, m.y0) = (c.f(), c.f(), c.f(), c.f());
            for ix in 0..nx {
                for _ in 0..ny {
                    m.xgrd.push(m.x0 + ix as f32 * m.sx);
                }
            }
            for _ in 0..nx {
                for iy in 0..ny {
                    m.ygrd.push(m.y0 + iy as f32 * m.sy);
                }
            }
        } else if gtype == 3 {
            // W3IOGR, UNGTYPE. Preserve double precision coordinates for IS_IN_UNGRID.
            assert!(allow_mesh && m.is_ww3_gpu(), "unstructured grids require the PDLIB model reader");
            assert_eq!(ny, 1);
            assert_eq!(c.len(), 136, "unexpected PDLIB solver record");
            let mut mesh = crate::mesh::Mesh::default();
            mesh.solver = c.b.to_vec();
            c.skip(60);
            let nt = c.i() as usize;
            assert_eq!(c.i() as usize, 3*nt);
            mesh.max_conn = c.i();
            assert_eq!(c.i(), 0, "unexpected global PDLIB connectivity");
            c = r.next();
            (m.x0, m.y0, m.sx, m.sy) = (c.f(), c.f(), c.f(), c.f());
            let _dxymax = c.f();
            mesh.xy = (0..nx).map(|_| [c.d(), 0.]).collect();
            for xy in &mut mesh.xy { xy[1] = c.d(); }
            m.xgrd = mesh.xy.iter().map(|p| p[0] as f32).collect();
            m.ygrd = mesh.xy.iter().map(|p| p[1] as f32).collect();
            mesh.triangles = (0..nt).map(|_| std::array::from_fn(|_| c.i() as usize - 1)).collect();
            // The implicit solver reconstructs local geometry in single precision.
            // Skip global TRIA, LEN, IEN, ANGLE0, ANGLE, SI and extrema,
            // then INDEX_CELL, CCON, COUNTCON, IE_CELL and POS_CELL.
            c.skip(104 * nt + 8 * nx + 12 + 4 * (3 * nx + 1 + 6 * nt));
            mesh.status = (0..nx).map(|_| {
                let s = i16::from_be_bytes(c.b[c.p..c.p+2].try_into().unwrap());
                c.skip(2);
                s
            }).collect();
            c.skip(2*nx);
            mesh.directions = c.b[c.p..c.p+nx*nth].to_vec();
            c.skip(nx*nth + 4*(nx+1+9*nt));
            m.mesh = Some(mesh);
        } else {
            m.xgrd = c.fs(ny * nx);
            m.ygrd = c.fs(ny * nx);
        }
        c.done("SX");

        let mut c = r.next();
        m.zb = c.fs(nsea);
        m.maptmp = c.is(ny * nx);
        m.mapfs = c.is(ny * nx);
        m.mapsf = c.is(nsea * 3);
        m.trflag = c.i();
        c.done("ZB");
        // The file holds zeros in the third column; W3IOGR's read fills it.
        for i in 0..nsea {
            m.mapsf[i + 2 * nsea] = m.mapsf[i + nsea] + (m.mapsf[i] - 1) * m.ny;
        }
        if m.trflag != 0 {
            let mut c = r.next();
            m.trnx = c.fs(ny * nx);
            m.trny = c.fs(ny * nx);
            c.done("TRNX");
        }

        let mut c = r.next();
        m.dtcfl = c.f();
        m.dtcfli = c.f();
        m.dtmax = c.f();
        m.dtmin = c.f();
        m.dmin = c.f();
        m.ctmax = c.f();
        (m.fice0, m.ficen, m.ficel, m.pfmove) = (c.f(), c.f(), c.f(), c.f());
        m.fldry = c.i() != 0;
        m.flcx = c.i() != 0;
        m.flcy = c.i() != 0;
        m.flcth = c.i() != 0;
        m.flck = c.i() != 0;
        m.flsou = c.i() != 0;
        m.flbpi = c.i() != 0;
        m.flbpo = c.i() != 0;
        // CLATS, CLATIS and CTHG0S are (0:NSEA).
        m.clat0[0] = c.f();
        m.clats = c.fs(nsea);
        m.clat0[1] = c.f();
        m.clatis = c.fs(nsea);
        m.clat0[2] = c.f();
        m.cthg0s = c.fs(nsea);
        (m.stexu, m.steyu, m.stedu) = (c.f(), c.f(), c.f());
        (m.iicehmin, m.iicehinit) = (c.f(), c.f());
        m.iicedisp = c.i() != 0;
        m.icescales = c.fs(4);
        m.caltype = c.text(8);
        m.cmprtrck = c.i() != 0;
        m.iicehfac = c.f();
        // The reader names these in another order than the writer; the file holds the writer's.
        (m.iicehdisp, m.iiceddisp, m.iicefdisp) = (c.f(), c.f(), c.f());
        m.btbeta = c.f();
        if m.is_ww3_gpu() {
            m.ic_numerics = Some(c.i() != 0);
        }
        m.aaircmin = c.f();
        m.aairgb = c.f();
        c.done("DTCFL");

        let mut c = r.next();
        m.gridshift = c.d();
        c.done("GRIDSHIFT");
        if gtype == 3 {
            let mut c = r.next();
            let _nitersec1 = c.i();
            c.done("NITERSEC1");
        }

        let mut c = r.next();
        m.mapwn = c.is(nfull);
        m.mapth = c.is(nfull);
        m.dth = c.f();
        m.th = c.fs(nth);
        m.esin = c.fs(nfull);
        m.ecos = c.fs(nfull);
        m.es2 = c.fs(nfull);
        m.esc = c.fs(nfull);
        m.ec2 = c.fs(nfull);
        m.xfr = c.f();
        m.fr1 = c.f();
        m.sig = c.fs(nk + 2);
        m.sig2 = c.fs(nspec);
        m.dsip = c.fs(nk + 2);
        m.dsii = c.fs(nk);
        m.dden = c.fs(nk);
        m.dden2 = c.fs(nspec);
        m.fte = c.f();
        m.ftf = c.f();
        m.ftwn = c.f();
        m.fttr = c.f();
        m.ftwl = c.f();
        m.facti1 = c.f();
        m.facti2 = c.f();
        m.fachfa = c.f();
        m.fachfe = c.f();
        c.done("MAPWN");

        let mut c = r.next();
        m.e3df = c.is(15);
        m.p2msf = c.is(3);
        m.us3df = c.is(3);
        m.usspf = c.is(2);
        m.ussp_wn = c.fs(25);
        c.done("E3DF");
        let mut c = r.next();
        let nbot = *m.nbo.last().unwrap() as usize;
        m.xbpo = c.fs(nbot);
        m.ybpo = c.fs(nbot);
        m.rdbpo = c.fs(nbot * 4);
        m.ipbpo = c.is(nbot * 4);
        m.isbpo = c.is(nbot * 4);
        c.done("XBPO");
        let mut c = r.next();
        m.ihmax = c.i();
        m.hspmin = c.f();
        m.wsmult = c.f();
        m.wscut = c.f();
        m.flcomb = c.i() != 0;
        m.noswll = c.i();
        m.ptmeth = c.i();
        m.ptfcut = c.f();
        c.done("IHMAX");

        let mut c = r.next();
        m.facp = c.f();
        m.xrel = c.f();
        m.xflt = c.f();
        (m.fxfm, m.fxpm) = (c.f(), c.f());
        (m.xft, m.xfc, m.facsd) = (c.f(), c.f(), c.f());
        m.fhmax = c.f();
        m.ffacberg = c.f();
        m.delab = c.f();
        m.fwtable = c.fs(301);
        c.done("FACP");
        if gtype == 3 {
            assert!(m.fnames[..4].iter().all(|name| name == "Not defined"), "expected LN0 ST0 NL0 BT0");
            let mut c = r.next();
            (m.sdbc1, m.sdbc2, m.fdonly) = (c.f(), c.f(), c.i() != 0);
            c.done("SDBC1");
            let mut c = r.next();
            (m.wdcg, m.wdth) = (c.f(), c.f());
            c.done("WDCG");
            assert!(r.try_next().is_none(), "unsupported PDLIB source records");
            return m;
        }

        let mut c = r.next();
        if c.len() == 4 {
            m.rwindc = Some(c.f());
            c = r.next();
        }
        if c.len() == (14 + 10 * (m.nsea as usize + 1)) * 4 {
            m.rref = c.is(4).try_into().unwrap();
            m.ref1 = Some(c.fs(10).try_into().unwrap());
            m.reflc = (0..=m.nsea).map(|_| std::array::from_fn(|_| c.f())).collect();
            m.refld = (0..=m.nsea).map(|_| std::array::from_fn(|_| c.i())).collect();
            c.done("REF1");
            c = r.next();
        }
        if m.fnames[10] == "Ice sink term (empirical)" {
            assert_eq!(c.i(), 1, "only IC4 method 1 is implemented");
            c.fs(16 + 16 + 5);
            m.ic4 = Some([c.f(), c.f()]);
            c.done("IC4");
            c = r.next();
        }
        let split = m.is_ww3_gpu();
        let st6 = m.fnames[1] == "BYDB input and dissipation";
        if st6 {
            m.st6.drag = c.f();
            c.done("FLX4");
            c = r.next();
        }
        let gfs = m.fnames[0] == "------------------------------";
        if !gfs {
            (m.slnc1, m.fspm, m.fshf) = (c.f(), c.f(), c.f());
            c.done("SLNC1");
            c = r.next();
        }
        if st6 {
            let q = &mut m.st6;
            q.enabled = 1;
            q.input.sin6a0 = c.f();
            q.input.ww3_gpu = 1;
            q.diss.sds6et = c.i();
            q.diss.sds6a1 = c.f();
            q.diss.sds6a2 = c.f();
            q.diss.sds6p1 = c.i();
            q.diss.sds6p2 = c.i();
            q.swell_on = c.i() as u32;
            q.swell.swl6b1 = c.f();
            q.swell.swl6cstb1 = c.i();
            q.input.sin6ws = c.f();
            q.fc = c.f();
            q.chk = [c.f(), c.f(), c.f(), c.f()];
            q.cap = c.i() as u32;
            c.done("ST6");
            q.fxfm = m.fxfm;
            q.fxpm = m.fxpm;
            q.nk10 = ww3_kernels::sin6::nk10hz(m.nk, m.sig[1], m.xfr) as u32;
            (q.input.nk, q.input.nth, q.input.nspec, q.input.dth, q.input.xfr) = (m.nk, m.nth, m.nk*m.nth, m.dth, m.xfr);
            (q.diss.nk, q.diss.nth, q.diss.dth, q.diss.xfr) = (m.nk, m.nth, m.dth, m.xfr);
            (q.swell.nk, q.swell.nth, q.swell.dth) = (m.nk, m.nth, m.dth);
            q.means = ww3_kernels::spr6::Spr6Params { nk:m.nk, nth:m.nth, dth:m.dth, fte:m.fte, ftf:m.ftf, ftwn:m.ftwn };
        } else {
            m.zzwnd = c.f();
            m.aalpha = c.f();
            m.zz0max = c.f();
            m.bbeta = c.f();
            m.ssinthp = c.f();
            m.zzalp = c.f();
            m.ttauwshelter = c.f();
            m.sswellfpar = c.i();
            m.sswellf = c.fs(7);
            m.ssinbr = c.f();
            m.zz0rat = c.f();
            m.ssdsc = c.fs(21);
            m.ssdsiso = c.i();
            m.ssdsbr = c.f();
            m.ssdsbt = c.f();
            m.ssdsbm = c.fs(5);
            m.ssdsp = c.f();
            m.ssdscos = c.f();
            m.ssdsdth = c.f();
            m.wwnmeanp = c.f();
            m.wwnmeanptail = c.f();
            m.sstxftf = c.f();
            m.sstxftftail = c.f();
            m.sstxftwn = c.f();
            c.f(); // SSTXFTF again
            c.f(); // SSTXFTWN again
            m.ssdsbrf1 = c.f();
            m.ssdsbrf2 = c.f();
            m.ssdsbrfdf = c.i();
            m.ssdsbck = c.f();
            m.ssdsabk = c.f();
            m.ssdspbk = c.f();
            m.ssdsbint = c.f();
            m.ffxpm = c.f();
            m.ffxfm = c.f();
            m.ffxfa = c.f();
            m.ssdshck = c.f();
            if !split {
                m.read_stress(&mut c);
                m.tauhft2 = c.fs(101 * 201 * 51);
            }
            m.iktab = c.is(nk * NDTAB);
            m.dcki = c.fs(NKHS * NKD);
            m.qbi = c.fs(NKHS * NKD);
            // SATINDICES and SATWEIGHTS are (NTH-1, NTH) here, read from what is left of the record.
            let left = c.len() - c.p;
            let sat = left - 4 - nspec * nspec * 4 - if split { 15 * 4 } else { 0 };
            assert_eq!(sat % (8 * nth), 0, "invalid ST4 saturation table");
            m.sat_n = (sat / 8 / nth) as i32;
            m.satindices = c.is(sat / 8);
            m.satweights = c.fs(sat / 8);
            m.dikcumul = c.i();
            m.cumulw = c.fs(nspec * nspec);
            if split {
                m.sintailpar = c.fs(5);
                m.capchnk = c.fs(10);
                assert!(m.sintailpar[0] > 0.5, "non-tabulated ST4 tail is not implemented");
            }
            c.done("ST4");
            if split {
                let mut c = r.next();
                m.read_stress(&mut c);
                c.done("TAUT");
                if m.ttauwshelter > 0. {
                    let mut c = r.next();
                    m.tauhft2 = c.fs(101 * 201 * 51);
                    c.done("TAUHFT2");
                }
            }

        }
        let mut c = r.next();
        (m.snlc1, m.lam, m.kdcon, m.kdmn) = (c.f(), c.f(), c.f(), c.f());
        (m.snls1, m.snls2, m.snls3) = (c.f(), c.f(), c.f());
        if split {
            // Preserve mixed integer and real fields as raw words.
            m.nl1_extra = c.is(11);
        }
        c.done("SNLC1");

        let mut c = r.next();
        if m.fnames[3] == "SHOWEX" {
            m.sbtcx.copy_from_slice(&c.fs(10));
            m.sed_d50 = c.fs(nsea + 1);
            m.sed_psic = c.fs(nsea + 1);
            c.done("SBTCX");
            m.erftable = vec![0.; 301];
            if m.is_ww3_gpu() {
                // WW3@c0eacbc4 w3sbt4md.F90:300-308. Round erf to binary32
                // before forming the probability. The positive series for |x| <= 4
                // avoids cancellation at the ends of the table.
                for (i, entry) in m.erftable.iter_mut().enumerate() {
                    let x = (-4. + i as f32 * ww3_kernels::sbt4::delxerf()) as f64;
                    let (mut term, mut sum) = (1., 1.);
                    for n in 1.. {
                        term *= 2. * x * x / (2 * n + 1) as f64;
                        if sum + term == sum { break; }
                        sum += term;
                    }
                    let erf = (std::f64::consts::FRAC_2_SQRT_PI * x * (-x * x).exp() * sum) as f32;
                    *entry = (1. + erf) / 2.;
                }
            } else {
                ww3_kernels::sbt4::tabu_erf(&mut m.erftable);
            }
        } else {
            m.sbtc1 = c.f();
            c.done("SBTC1");
        }

        let mut c = r.next();
        (m.sdbc1, m.sdbc2) = (c.f(), c.f());
        m.fdonly = c.i() != 0;
        c.done("SDBC1");
        let mut c = r.next();
        if m.fnames[10] == "Ice sink term (uniform k_i)" {
            m.is1 = Some([c.f(), c.f()]);
            c.done("SIS1");
            c = r.next();
        }
        (m.wdcg, m.wdth) = (c.f(), c.f());
        c.done("WDCG");
        if gfs {
            let mut c = r.next();
            m.fld2 = Some((c.i(), [c.f(), c.f(), c.f(), c.f()]));
            c.done("FLD2");
        }
        m
    }

    fn read_stress(&mut self, c: &mut Rec<'_>) {
        self.delust = c.f();
        self.deltail = c.f();
        self.deltauw = c.f();
        self.delu = c.f();
        self.delalp = c.f();
        self.taut = c.fs(201 * 201);
        self.tauhft = c.fs(101 * 201);
    }

    pub fn snl1(&self) -> Snl1Tables {
        let given = Snl1Params {
            nk: self.nk,
            nth: self.nth,
            nspec: self.nk * self.nth,
            fachfe: self.fachfe,
            kdcon: self.kdcon,
            kdmn: self.kdmn,
            snlc1: self.snlc1,
            snls1: self.snls1,
            snls2: self.snls2,
            snls3: self.snls3,
            ..Default::default()
        };
        insnl1(given, self.dth, self.xfr, self.lam, &self.sig)
    }

    /// `flogrd` is `(FLOGRD(5,7), FLOGRD(5,8))`, which come from the run, not from this file.
    pub fn sds4(&self, flogrd: (bool, bool)) -> Sds4Params {
        let mut p = Sds4Params {
            ww3_gpu: self.is_ww3_gpu() as u32,
            nk: self.nk,
            nth: self.nth,
            nspec: self.nk * self.nth,
            // WW3@c0eacbc4 w3src4md.F90:2218 recomputes this even when INSIN4 wrote zero.
            dikcumul: if self.is_ww3_gpu() {
                ww3_kernels::nint(self.ssdsbrf1 / (self.xfr - 1.))
            } else {
                self.dikcumul
            },
            sxfr: 0.5 * (self.xfr - 1. / self.xfr),
            ssdsbrfdf: self.ssdsbrfdf,
            ssdsiso: self.ssdsiso,
            nkhs: NKHS as i32,
            nkd: NKD as i32,
            ndtab: NDTAB as i32,
            sat_n: self.sat_n,
            cumul_n: self.nk * self.nth,
            flogrd57: flogrd.0 as u32,
            flogrd58: flogrd.1 as u32,
            ssdsbr: self.ssdsbr,
            ssdsbt: self.ssdsbt,
            ssdsp: self.ssdsp,
            ssdsdth: self.ssdsdth,
            dth: self.dth,
            aairgb: self.aairgb,
            aaircmin: self.aaircmin,
            ..Default::default()
        };
        p.ssdsc.copy_from_slice(&self.ssdsc);
        p.ssdsbm.copy_from_slice(&self.ssdsbm);
        p
    }

    pub fn sin4(&self) -> Sin4Params {
        let mut p = Sin4Params {
            ww3_gpu: self.is_ww3_gpu() as u32,
            nk: self.nk,
            nth: self.nth,
            nspec: self.nk * self.nth,
            bbeta: self.bbeta,
            zzwnd: self.zzwnd,
            aalpha: self.aalpha,
            zzalp: self.zzalp,
            ttauwshelter: self.ttauwshelter,
            ssinthp: self.ssinthp,
            zz0rat: self.zz0rat,
            dth: self.dth,
            delust: self.delust,
            deltail: self.deltail,
            delalp: self.delalp,
            delab: self.delab,
            ..Default::default()
        };
        p.sswellf.copy_from_slice(&self.sswellf);
        p
    }

    pub fn spr4(&self) -> Spr4Params {
        Spr4Params {
            cumsigp: self.ssdsc[11],
            ww3_gpu: self.is_ww3_gpu() as u32,
            nk: self.nk,
            nth: self.nth,
            nspec: self.nk * self.nth,
            wwnmeanp: self.wwnmeanp,
            wwnmeanptail: self.wwnmeanptail,
            fte: self.fte,
            ftf: self.ftf,
            sstxftftail: self.sstxftftail,
            sstxftwn: self.sstxftwn,
            zzwnd: self.zzwnd,
            aalpha: self.aalpha,
            deltauw: self.deltauw,
            delu: self.delu,
        }
    }

    pub fn srce(&self, snl: Snl1Params, flogrd: (bool, bool)) -> SrceParams {
        let mut p = SrceParams {
            tr1: (self.fnames[5] == "------------------------------") as u32,
            nk: self.nk,
            nth: self.nth,
            nspec: self.nk * self.nth,
            fdonly: self.fdonly as u32,
            inflags2_4: 0,
            dmin: self.dmin,
            dtmax: self.dtmax,
            dtmin: self.dtmin,
            facti1: self.facti1,
            facti2: self.facti2,
            fachfa: self.fachfa,
            facp: self.facp,
            xflt: self.xflt,
            xrel: self.xrel,
            fhmax: self.fhmax,
            ffxfm: self.ffxfm,
            ffxpm: self.ffxpm,
            ffxfa: self.ffxfa,
            slnc1: self.slnc1,
            fspm: self.fspm,
            fshf: self.fshf,
            sbtc1: self.sbtc1,
            sdbc1: self.sdbc1,
            sdbc2: self.sdbc2,
            snl,
            st6: self.st6,
            sds: if self.st6.enabled != 0 { Default::default() } else { self.sds4(flogrd) },
            sin: if self.st6.enabled != 0 { Sin4Params { ww3_gpu: 1, ..Default::default() } } else { self.sin4() },
            spr: if self.st6.enabled != 0 { Default::default() } else { self.spr4() },
            btopt: if self.sed_d50.is_empty() { SRCE_BT1 } else { ww3_kernels::srce::SRCE_BT4 },
            sbt4: ww3_kernels::sbt4::Sbt4Params {
                ww3_gpu: self.is_ww3_gpu() as u32,
                nk: self.nk, nth: self.nth, sbtcx: self.sbtcx, delab: self.delab,
                delxerf: ww3_kernels::sbt4::delxerf(),
            },
            ..Default::default()
        };
        if let Some((choice, tail)) = self.fld2 {
            let mut nkt = self.nk as u32;
            let top = self.sig[self.nk as usize];
            let mut k = 0.5 * (top * top / ww3_kernels::constants::GRAV);
            assert!(self.xfr > 1. && k > 0.);
            while k < 366. {
                nkt += 1;
                assert!(nkt < 100000, "FLD2 tail exceeds grid capacity");
                k *= self.xfr * self.xfr;
            }
            p.fld2 = ww3_kernels::fld2::Params {
                enabled: 1, nkt: nkt + 1, choice, tail, xfr: self.xfr, facsd: self.facsd, fttr: self.fttr,
                thoff: self.th[0] / self.dth,
            };
        }
        p.icescales.copy_from_slice(&self.icescales);
        p
    }

    pub fn tables<'a>(&'a self, t: &'a Snl1Tables) -> SrceTables<'a> {
        SrceTables {
            sig: &self.sig,
            sig2: &self.sig2,
            dden: &self.dden,
            dden2: &self.dden2,
            ec2: &self.ec2,
            es2: &self.es2,
            esc: &self.esc,
            ecos: &self.ecos,
            esin: &self.esin,
            af11: &t.af11,
            pm: &t.pm,
            ic: &t.ic,
            satindices: &self.satindices,
            satweights: &self.satweights,
            cumulw: &self.cumulw,
            iktab: &self.iktab,
            dcki: &self.dcki,
            qbi: &self.qbi,
            fwtable: &self.fwtable,
            tauhft: &self.tauhft,
            tauhft2: &self.tauhft2,
            // The source packages share one read-only binding. ST6 reads DSII instead of TAUT.
            taut: if self.st6.enabled != 0 { &self.dsii } else { &self.taut },
            erftable: &self.erftable,
        }
    }
}
