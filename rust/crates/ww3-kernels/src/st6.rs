// SPDX-License-Identifier: MPL-2.0
//! Source package data for WW3@c0eacbc4 w3iogrmd.F90:1426-1435,1618-1645.
use crate::{sds6, sin6, spr6, swl6};

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Params {
    pub enabled: u32,
    pub drag: f32,
    pub input: sin6::Sin6Params,
    pub diss: sds6::Sds6Params,
    pub swell: swl6::Swl6Params,
    pub means: spr6::Spr6Params,
    pub swell_on: u32,
    pub cap: u32,
    pub chk: [f32; 4],
    pub fc: f32,
    pub fxfm: f32,
    pub fxpm: f32,
    pub nk10: u32,
}
