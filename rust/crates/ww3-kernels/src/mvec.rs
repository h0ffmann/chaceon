// SPDX-License-Identifier: MPL-2.0
//! A single lane of the x86-64 glibc 2.44 SSE4 expf and powf algorithms.
//! Both x86-64 builds use four-lane groups followed by scalar calls for the remainder.
//! See ww3-gpu/kokkos/tools/libm_bits/glibc_mathf.hpp:487-503,655-692.
#[cfg(ww3_mvec)]
use crate::mvec_tables::*;
#[cfg(ww3_mvec)]
include!(concat!(env!("OUT_DIR"), "/pow_tables.rs"));

pub const AVAILABLE: bool = cfg!(ww3_mvec);

/// MetOcean and the fork use different file formats, but the pinned x86-64
/// compiler and glibc give both the same scalar and vector math routines.
/// The tables are also detected when compiling for the device.
pub fn x86_math(fork: u32) -> bool {
    fork != 0 || AVAILABLE
}
use ww3_libm::{expf, powf};

pub fn exp(x: f32, lane: i32, n: i32, fork: u32) -> f32 {
    if !x86_math(fork) || lane > n / 4 * 4 || x.to_bits() & 0x7fffffff > 0x42aeac4f {
        return expf(x);
    }
    let f = f32::from_bits;
    let m = x * f(0x3fb8aa3b) + f(0x4b400000);
    let k = m - f(0x4b400000);
    let r = (x - k * f(0x3f317200)) - k * f(0x35bfbe8e);
    let mut p = f(0x3c07d9fe) * r + f(0x3d2b8392);
    p = p * r + f(0x3e2aacac);
    p = p * r + f(0x3effff34);
    p = p * r + f(0x3f7ffffe);
    f((m.to_bits() + 127) << 23) * (r * p + 1.)
}

// The host rejects the fork at grid selection when the reference tables are absent.
#[cfg(not(ww3_mvec))]
pub fn pow(x: f32, y: f32, _: i32, _: i32, _: u32) -> f32 {
    powf(x, y)
}

#[cfg(ww3_mvec)]
pub fn pow(x: f32, y: f32, lane: i32, n: i32, fork: u32) -> f32 {
    if !x86_math(fork)
        || lane > n / 4 * 4
        || (x.to_bits().wrapping_sub(0x80800000) as i32) >= -16777217
        || !y.is_finite()
    {
        return powf(x, y);
    }
    let f = f64::from_bits;
    let bits = (x as f64).to_bits();
    let scaled = f((bits & 0x000fffffffffffff) | 0x3f50000000000000);
    let mantissa = x.to_bits() & 0x7fffff;
    let (mut lo, mut hi) = (0, START.len() - 1);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if START[mid] <= mantissa {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let r = RCP[lo] as usize;
    let q = scaled * r as f64 - 1.;
    let bias = if r > 724 { 1023. } else { 1022. };
    let t = (f(0x3fd55555555543c5) * q + f(0xbfdffffffffff81f)) * (q * q);
    let s = f(LOG[r - 512]) + (q + t);
    let v = (((bits >> 52) as f64 - bias) * f(0x3fe62e42fefa39ef) + s) * y as f64;
    if (v.to_bits() >> 32) & 0x7fffffff > 0x4059fe36 {
        return powf(x, y);
    }
    let shift = f(0x4338000000000000);
    let w = f(0x40a71547652b82fe) * v;
    let tt = (w - 0.5) + shift;
    let frac = (w - (tt - shift)) * f(0x3f362f3904051fa1);
    let tb = tt.to_bits();
    let base = f(EXP[(tb & 2047) as usize]);
    f((base + frac * base)
        .to_bits()
        .wrapping_add((tb >> 11) << 52)) as f32
}

/// One lane of glibc 2.44 _ZGVbN4v_tanhf, SSE4 path. The top mantissa
/// bits and exponent select one cubic in the absolute input.
pub fn tanh(x: f32, lane: i32, n: i32, fork: u32) -> f32 {
    #[cfg(ww3_mvec)]
    if fork != 0 && lane <= n / 4 * 4 && x.is_finite() {
        let index = ((x.to_bits() & 0x7ff80000).max(0x3cf80000) - 0x3cf80000).min(0x04280000);
        let i = (index >> 17) as usize;
        let c = |j: usize| f64::from_bits(TANH[i + j]);
        let a = x.abs() as f64;
        let value = ((c(3) * a + c(2)) * a + c(1)) * a + c(0);
        return (value as f32).copysign(x);
    }
    let _ = (lane, n);
    crate::fork_math::tanh(x, fork)
}

// One lane of glibc 2.44 _ZGVbN4v_cosf, as in ww3-gpu
// kokkos/tools/libm_bits/glibc_mathf.hpp:505-556.
pub fn cos(x: f32) -> f32 {
    if !(x.abs() <= 10000.) {
        return ww3_libm::sincosf(x).1;
    }
    let f = f32::from_bits;
    let shifted = (f(0x3fc90fdb) + x) * f(0x3ea2f983) + f(0x4b400000);
    let y = (shifted - f(0x4b400000)) - 0.5;
    trig_poly(x, y, shifted)
}

pub fn sin(x: f32) -> f32 {
    if !(x.abs() <= 10000.) {
        return ww3_libm::sincosf(x).0;
    }
    let f = f32::from_bits;
    let shifted = x.abs() * f(0x3ea2f983) + f(0x4b400000);
    let v = trig_poly(x.abs(), shifted - f(0x4b400000), shifted);
    f(v.to_bits() ^ (x.to_bits() & 0x80000000))
}

fn trig_poly(x: f32, y: f32, shifted: f32) -> f32 {
    let f = f32::from_bits;
    let mut r = x - y * f(0x40490000);
    r -= y * f(0x3a7da000);
    r -= y * f(0x34222000);
    r -= y * f(0x2cb4611a);
    let r2 = r * r;
    let rs = f(r.to_bits() ^ (shifted.to_bits() << 31));
    let mut p = f(0x362edef8) * r2 + f(0xb94fb7ff);
    p = p * r2 + f(0x3c08876a);
    p = p * r2 + f(0xbe2aaaa6);
    rs + (r2 * p) * rs
}
