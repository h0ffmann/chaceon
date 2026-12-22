// SPDX-License-Identifier: MPL-2.0 AND MIT
//! CORE-MATH binary32 tanh, as used by glibc 2.44.
/* Correctly-rounded hyperbolic tangent function for binary32 value.

Copyright (c) 2022-2024 Alexei Sibidanov.

The original version of this file was copied from the CORE-MATH
project (file src/binary32/tanh/tanhf.c, revision b1ecd83).

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/

pub fn tanh(x: f32, fork: u32) -> f32 {
    if !crate::mvec::x86_math(fork) {
        return ww3_libm::tanhf(x);
    }
    let bits = x.to_bits() & 0x7fffffff;
    if x.is_nan() {
        return x + x;
    }
    if bits > 0x41102cb3 {
        return 1.0_f32.copysign(x);
    }
    if bits >> 23 < 102 {
        return x;
    }
    let z = x as f64;
    if bits >> 23 < 115 {
        let a = (-0.33333334_f32 * (x * x)) as f64;
        return (z * a + z) as f32;
    }
    let z2 = z * z;
    let z4 = z2 * z2;
    let z8 = z4 * z4;
    let poly = |c: [f64; 8]| {
        let a = c[0] + z2 * c[1];
        let b = c[2] + z2 * c[3];
        let d = c[4] + z2 * c[5];
        let e = c[6] + z2 * c[7];
        (a + z4 * b) + z8 * (d + z4 * e)
    };
    let num = poly([
        1.0,
        0.14869591254532963,
        0.00551287098907202,
        7.653349704714027e-05,
        4.4724281332217524e-07,
        1.0666590627970085e-09,
        8.352093632538344e-13,
        9.376645859884988e-17,
    ]);
    let den = poly([
        1.0,
        0.4820292458786627,
        0.03285595294862704,
        0.0007262056643542124,
        6.510296665448557e-06,
        2.4619801106746077e-08,
        3.5204157099784045e-11,
        1.2726168760182741e-14,
    ]);
    (z * num / den) as f32
}
/* Correctly-rounded radix-10 logarithm function for binary32 value.

Copyright (c) 2022-2026 Alexei Sibidanov.

This file is part of the CORE-MATH project
project (file src/binary32/log10/log10f.c, revision ebff4c43).

(The permission notice is the one above, word for word, in glibc's file.)
*/

// W3SIN4 calls this only for roughness ratios >= 3. W3SBT4 extends the range to 0.3.
pub fn log10(x: f32, fork: u32) -> f32 {
    if !crate::mvec::x86_math(fork) || x < 0.3 || !x.is_finite() {
        return ww3_libm::log10f(x);
    }
    const TR: [f64; 65] = [
        1.0,
        0.9846153855323792,
        0.969696968793869,
        0.9552238807082176,
        0.9411764703691006,
        0.9275362323969603,
        0.9142857138067484,
        0.9014084506779909,
        0.8888888880610466,
        0.876712329685688,
        0.8648648653179407,
        0.8533333335071802,
        0.8421052638441324,
        0.8311688303947449,
        0.8205128200352192,
        0.8101265821605921,
        0.8000000007450581,
        0.7901234570890665,
        0.7804878056049347,
        0.7710843365639448,
        0.7619047611951828,
        0.7529411762952805,
        0.744186045601964,
        0.7356321830302477,
        0.7272727265954018,
        0.7191011235117912,
        0.7111111115664244,
        0.7032967042177916,
        0.6956521738320589,
        0.6881720423698425,
        0.6808510646224022,
        0.673684211447835,
        0.666666666045785,
        0.6597938146442175,
        0.6530612241476774,
        0.6464646458625793,
        0.6400000005960464,
        0.6336633656173944,
        0.627450980246067,
        0.6213592234998941,
        0.615384615957737,
        0.6095238104462624,
        0.6037735845893621,
        0.5981308408081532,
        0.5925925932824612,
        0.5871559642255306,
        0.5818181820213795,
        0.5765765774995089,
        0.5714285708963871,
        0.5663716811686754,
        0.5614035092294216,
        0.5565217398107052,
        0.551724137738347,
        0.5470085479319096,
        0.5423728805035353,
        0.5378151256591082,
        0.533333333209157,
        0.5289256200194359,
        0.5245901644229889,
        0.5203252024948597,
        0.5161290317773819,
        0.5120000001043081,
        0.5079365074634552,
        0.5039370078593493,
        0.5,
    ];
    const TL: [f64; 65] = [
        -1.5987211554602254e-14,
        0.006733382254484161,
        0.01336396196243377,
        0.019894828666364744,
        0.026328938823450224,
        0.032669116513199134,
        0.03891806625786707,
        0.04507837474781176,
        0.051152522851833554,
        0.05714288568152596,
        0.06305174551955964,
        0.06888128931931946,
        0.07463361794297847,
        0.08031075159304697,
        0.0859146289593699,
        0.09144711736973643,
        0.09691001260357217,
        0.10230504473043137,
        0.10763387799534528,
        0.1128981188345579,
        0.11809931248244676,
        0.12323895183150664,
        0.12831847779052916,
        0.13333927915294033,
        0.1383026985707337,
        0.14321003271156815,
        0.1480625351773498,
        0.15286141776840695,
        0.15760785341221065,
        0.16230297497450022,
        0.1669478791102102,
        0.17154363071088186,
        0.17609125946013351,
        0.18059176014330572,
        0.1850461019361051,
        0.18945522101811502,
        0.1938200256116286,
        0.1981414002916851,
        0.20242019787913146,
        0.20665725058223308,
        0.21085336491040893,
        0.215009324428774,
        0.21912589150838047,
        0.2232038039288199,
        0.22724378099746123,
        0.2312465232741803,
        0.2352127110226463,
        0.23914300410757447,
        0.24303804909074672,
        0.24689846968911106,
        0.2507248769986597,
        0.25451786583884395,
        0.2582780153946909,
        0.2620058870291598,
        0.2657020340047624,
        0.2693669877246184,
        0.2730012721648387,
        0.2766053961808713,
        0.2801798562863768,
        0.2837251380874764,
        0.28724171158280015,
        0.29073003893567584,
        0.294190571538128,
        0.29762374698469335,
        0.3010299956639652,
    ];
    let b: [f64; 3] = [0.4342944825305097, -0.2171537639402152, 0.14474655973900713];
    let c: [f64; 7] = [
        0.4342944819032518,
        -0.2171472409516272,
        0.14476482730105739,
        -0.10857362030408772,
        0.08685889777743865,
        -0.07238812530018697,
        0.062026410488936715,
    ];
    let e = ((x.to_bits() >> 23) as i32 - 127) as f64;
    let m = x.to_bits() & 0x7fffff;
    let j = ((m + 65536) >> 17) as usize;
    let z = f32::from_bits(m | 0x3f800000) as f64 * TR[j] - 1.;
    let z2 = z * z;
    let r = ((e * core::f64::consts::LOG10_2 + TL[j]) + z * b[0]) + z2 * (b[1] + z * b[2]);
    if r as f32 == (r + 9.802997302799099e-11) as f32 {
        return r as f32;
    }
    let mut f =
        z * ((c[0] + z * c[1]) + z2 * ((c[2] + z * c[3]) + z2 * (c[4] + z * c[5] + z2 * c[6])));
    f += -5.8314879359043e-17 * e;
    f += TL[j] - TL[0];
    let el = e * 0.30102999566398125;
    let mut r = el + f;
    if r.to_bits() & 0xfffffff == 0 {
        r += ((el - r) + f) * 32.;
    }
    r as f32
}
/* Correctly-rounded arctangent function of two binary32 values.

Copyright (c) 2022-2024 Alexei Sibidanov and Paul Zimmermann.

The original version of this file was copied from the CORE-MATH
project (file src/binary32/atan2/atan2f.c, revision 9b28a4a).

(The permission notice is the one above, word for word, in glibc's file.)
*/

// The rational approximation covers ordinary finite ratios. The rare
// double-precision rounding boundary still needs the extended-precision path.
pub fn atan2(y: f32, x: f32, fork: u32) -> f32 {
    if !crate::mvec::x86_math(fork) || !x.is_finite() || !y.is_finite() || x == 0. || y == 0. {
        return ww3_libm::atan2f(y, x);
    }
    let gap = x.abs().to_bits() as i32 - y.abs().to_bits() as i32;
    let swap = gap < 0;
    let (x, y) = (x as f64, y as f64);
    let z = if swap { x / y } else { y / x };
    let z2 = z * z;
    let z4 = z2 * z2;
    let z8 = z4 * z4;
    let poly = |a: [f64; 7]| {
        ((a[0] + z2 * a[1]) + z4 * (a[2] + z2 * a[3])) + z8 * ((a[4] + z2 * a[5]) + z4 * a[6])
    };
    let num = poly([
        1.0,
        2.506848521335565,
        2.2855336234350774,
        0.9227540611112051,
        0.15965700667756133,
        0.0093982071883745,
        8.116266383809054e-05,
    ]);
    let den = poly([
        1.0,
        2.840181854668896,
        3.03226090832491,
        1.5083284691366383,
        0.35061013533424623,
        0.03311601651598859,
        0.0008307046818566012,
    ]);
    let offset = if swap {
        core::f64::consts::FRAC_PI_2
    } else if x < 0. {
        core::f64::consts::PI
    } else {
        0.
    };
    let v = if swap { -z } else { z };
    let offset = offset.copysign(y);
    let r = v * (if gap.abs() < 27 << 23 { num / den } else { 1. }) + offset;
    if (r.to_bits().wrapping_add(8) & 0xfffffff) > 16 {
        return r as f32;
    }
    // Near a binary32 rounding boundary, retain the residual of the division.
    let (a, b) = if swap { (x, y) } else { (y, x) };
    let lo = ww3_libm::fma64(z, -b, a) / b;
    if gap >= 25 << 23 {
        let e = lo + (-1. / 3. * z) * z2;
        let mut bits = z.to_bits();
        if bits & 0xfffffff == 0 {
            if z * e > 0. { bits += 1; } else { bits -= 1; }
        }
        return f64::from_bits(bits) as f32;
    }
    let pi2_lo = 6.123233995736766e-17_f64;
    let off_lo = if swap { pi2_lo } else if x < 0. { 2. * pi2_lo } else { 0. };
    atan2_precise(v, if swap { -lo } else { lo }, offset, off_lo.copysign(y))
}

fn muldd((a, al): (f64, f64), (b, bl): (f64, f64)) -> (f64, f64) {
    let h = a * b;
    let l = ww3_libm::fma64(a, b, -h) + (al * b + a * bl);
    let s = h + l;
    (s, (h - s) + l)
}

fn atan2_precise(z: f64, lo: f64, offset: f64, off_lo: f64) -> f32 {
    const C: [(f64, f64); 32] = [
        (1.0, -9.999371390980276e-27),
        (-0.3333333333333333, -1.8503696081891694e-17),
        (0.2, -1.1109570448589454e-17),
        (-0.14285714285714285, -6.906377603268134e-18),
        (0.11111111111111104, -6.04986207547041e-19),
        (-0.0909090909090874, -4.813186107306423e-18),
        (0.07692307692296789, 6.0635784048294865e-18),
        (-0.06666666666423005, 5.357368392422845e-19),
        (0.05882352937094788, -3.0234229312063074e-18),
        (-0.052631578418319884, 7.121906314230013e-19),
        (0.047619042181978474, 3.2606056478649954e-18),
        (-0.04347821570541953, 2.1474249882470664e-18),
        (0.039999692056834395, -1.4496021955960109e-18),
        (-0.037035291887394496, 8.394614713005368e-19),
        (0.03447445331733282, 3.57321674047701e-19),
        (-0.03222458593057924, -6.05919930630252e-19),
        (0.030187892413408284, 8.550359777848272e-19),
        (-0.028231467664296316, 8.645756239029875e-19),
        (0.026160406443643782, -1.1013132206776929e-18),
        (-0.02372363694711401, 5.82053126354201e-19),
        (0.0206884675894418, 8.78953163493978e-19),
        (-0.016981732349686016, 9.51948710384928e-19),
        (0.012817485672589527, -7.742239346647683e-19),
        (-0.008687313963361743, -5.63071564570556e-19),
        (0.005163618439611815, 3.2806307955849715e-19),
        (-0.00262691892479603, -1.373777510443008e-19),
        (0.0011135875725313154, -6.618746076431752e-20),
        (-0.0003808088264492978, 1.5620808802045265e-20),
        (0.00010056717515235685, -5.194627331100907e-21),
        (-1.919552508092125e-05, 8.202890655529531e-22),
        (2.35167210652331e-06, -1.3883775330103416e-22),
        (-1.3863591848022874e-07, -1.0947593470915086e-23),
    ];
    let square = muldd((z, lo), (z, lo));
    let mut p = C[31];
    for i in (0..31).rev() {
        let (h, l) = muldd(square, p);
        let s = h + C[i].0;
        p = (s, l + (((C[i].0 - s) + h) + C[i].1));
    }
    let (ph, pl) = muldd((z, lo), p);
    let sh = ph + offset;
    let sl = ((offset - sh) + ph) + pl + off_lo;
    let th = sh as f32 as f64;
    let mut tm = (sh - th) + sl;
    let tiny = th * f64::from_bits((1023 - 60) << 52);
    if th + tiny == th - tiny {
        let half = f64::from_bits((th.to_bits() & (0x7ff << 52)).wrapping_sub(24 << 52));
        tm *= if tm.abs() > half { 1.25 } else { 0.75 };
    }
    (th + tm) as f32
}
