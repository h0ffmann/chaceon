// SPDX-License-Identifier: MPL-2.0
//! WW3's numerics. Every routine is a translation of the Fortran at the `WW3/` pin; the rules are
//! `AGENTS.md`, "Translate, don't improve", and `docs/FLOAT_REPRESENTATION_202610.md`.
#![no_std]

#[macro_use]
mod util;

pub use util::nint;

pub mod constants;
pub mod flx1;
pub mod flx2;
pub mod pro3;
pub mod ulev;
pub mod pdlib;
pub mod sbt4;
pub mod real;
pub mod sds3;
pub mod sds1;
pub mod sds4;
pub mod sds6;
pub mod sin3;
pub mod sic1;
pub mod sin1;
pub mod sin4;
pub mod sis1;
pub mod snl1;
pub mod spr3;
pub mod spr1;
pub mod srce;
pub mod sin6;
pub mod sin2;
pub mod flx4;
pub mod spr2;
pub mod swl6;
pub mod sds2;
pub mod spr6;
pub mod flx3;
pub mod mvec;
#[cfg(ww3_mvec)]
mod mvec_tables;
pub mod fork_math;
pub mod str1;
pub mod fld2;
pub mod st6;
pub mod ref1;
