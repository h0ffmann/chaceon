// SPDX-License-Identifier: MPL-2.0
//! The parts of WW3 that run on the host. `std` math here calls the platform's libm, so these bits
//! are the reference's only on its Linux image.

pub mod bound;
pub mod capture;
pub mod cspc;
pub mod disp;
pub mod finp;
pub mod fortfmt;
pub mod grid;
pub mod gridio;
pub mod gridpre;
mod mesh;
pub mod gridsru;
pub mod insin3;
pub mod insin4;
pub mod insnl1;
pub mod iobc;
pub mod iogr;
pub mod iotr;
pub mod iogo;
pub mod iors;
pub mod moddef;
pub mod ncread;
pub mod nml;
pub mod prep;
pub mod pdlib;
pub mod prnc;
pub mod outf;
pub mod outp;
pub mod partition;
pub mod ounf;
pub mod ounfmeta;
pub mod ounp;
pub mod shel;
pub mod strt;
pub mod trck;
pub mod wtime;
pub mod inptab;
pub mod capture_sin2;
mod skewness;
