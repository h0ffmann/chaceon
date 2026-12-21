// SPDX-License-Identifier: MPL-2.0
// The x86-64 reference's four-lane powf uses two glibc tables. Read the
// installed data at build time, without linking libmvec or shipping its tables.
// As in ww3-gpu/kokkos/tools/libm_bits/gen_tables.cpp, reject different data.
use std::{env, fs, path::PathBuf};

fn table(bytes: &[u8], first: u64, n: usize, checksum: u64) -> Option<Vec<u64>> {
    // A stripped library may have no local __svml_spow_data symbol.
    let start = first.to_le_bytes();
    for (i, word) in bytes.chunks_exact(8).enumerate() {
        if word != start {
            continue;
        }
        let data = bytes.get(i * 8..(i + n) * 8)?;
        let hash = data.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
        if hash == checksum {
            return Some(
                data.chunks_exact(8)
                    .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
                    .collect(),
            );
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-env-changed=CHACEON_LIBMVEC");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ww3_mvec)");
    let path = env::var_os("CHACEON_LIBMVEC")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/lib/x86_64-linux-gnu/libmvec.so.1"));
    if !path.exists() && env::var_os("CHACEON_LIBMVEC").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed={}", path.display());
    let bytes = fs::read(&path).expect("read CHACEON_LIBMVEC");
    let log = table(&bytes, 0x8000000000000000, 520, 0x1105ec54db83f8ca);
    let exp = table(&bytes, 0x3feffffffc27dd9e, 2048, 0x7614af5a9fad2957);
    if let (Some(log), Some(exp)) = (log, exp) {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pow_tables.rs");
        fs::write(
            out,
            format!("const LOG: [u64; 520] = {log:?};\nconst EXP: [u64; 2048] = {exp:?};\n"),
        )
        .unwrap();
        println!("cargo:rustc-cfg=ww3_mvec");
    } else if env::var_os("CHACEON_LIBMVEC").is_some() {
        panic!("CHACEON_LIBMVEC does not contain the ww3-gpu glibc 2.44 powf tables");
    }
}
