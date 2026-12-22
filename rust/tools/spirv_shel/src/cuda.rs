// SPDX-License-Identifier: MPL-2.0
//! Launch the Rust-CUDA kernels assembled with ptxas --fmad=false.
//! Usage: cuda_shel <chaceon_smXX.cubin> <case directory>.
mod bindings;
mod cuda_pdlib;
mod cuda_dist;
use bindings::Which;
use std::ffi::{CString, c_char, c_void};
use std::ptr::null_mut;
use ww3_host::{nml::read_case, shel::run};
use ww3_kernels::{pro3::Ktp3Point, srce::SrcePoint};

type Handle = *mut c_void;
#[link(name = "cuda")]
unsafe extern "C" {
    fn cuInit(flags: u32) -> i32;
    fn cuDevicePrimaryCtxRetain(ctx: *mut Handle, dev: i32) -> i32;
    fn cuDevicePrimaryCtxRelease_v2(dev: i32) -> i32;
    fn cuCtxSetCurrent(ctx: Handle) -> i32;
    fn cuModuleLoad(module: *mut Handle, file: *const c_char) -> i32;
    fn cuModuleUnload(module: Handle) -> i32;
    fn cuModuleGetFunction(f: *mut Handle, module: Handle, name: *const c_char) -> i32;
    fn cuMemAlloc_v2(ptr: *mut u64, size: usize) -> i32;
    fn cuMemFree_v2(ptr: u64) -> i32;
    fn cuMemsetD32_v2(dst: u64, value: u32, count: usize) -> i32;
    fn cuMemcpyHtoD_v2(dst: u64, src: *const c_void, size: usize) -> i32;
    fn cuMemcpyDtoH_v2(dst: *mut c_void, src: u64, size: usize) -> i32;
    fn cuLaunchKernel(
        f: Handle,
        gx: u32,
        gy: u32,
        gz: u32,
        bx: u32,
        by: u32,
        bz: u32,
        shared: u32,
        stream: Handle,
        args: *mut Handle,
        extra: *mut Handle,
    ) -> i32;
    fn cuCtxSynchronize() -> i32;
}

#[track_caller]
fn check(code: i32) {
    assert_eq!(code, 0, "CUDA driver error {code}");
}

#[derive(Default)]
struct Buffer {
    ptr: u64,
    size: usize,
}

impl Buffer {
    fn allocate(&mut self, size: usize) {
        if self.ptr == 0 {
            // Empty slices still require a non-null aligned address.
            unsafe { check(cuMemAlloc_v2(&mut self.ptr, size.max(4))) };
            self.size = size;
        }
        assert_eq!(self.size, size, "grid changed during a CUDA run");
    }

    fn write(&mut self, data: &[u8]) {
        self.allocate(data.len());
        unsafe { check(cuMemcpyHtoD_v2(self.ptr, data.as_ptr().cast(), data.len())) };
    }

    fn read<T>(&self, out: &mut [T]) {
        assert!(size_of_val(out) <= self.size);
        unsafe {
            check(cuMemcpyDtoH_v2(
                out.as_mut_ptr().cast(),
                self.ptr,
                size_of_val(out),
            ))
        };
    }
}

struct Gpu {
    exchange: Option<cuda_dist::Exchange>,
    module: Handle,
    functions: [Handle; 4],
    implicit: [Buffer; 15],
    transport: [Buffer; 15],
    sources: [Buffer; 16],
    buffers: [Vec<Buffer>; 4],
    tables: [bool; 3],
    boundary_bound: bool,
    va: Buffer,
    xy: [u32; 3],
    dispatches: usize,
    up: usize,
    down: usize,
}

impl Gpu {
    fn new(path: &str) -> Self {
        assert!(
            path.ends_with(".cubin"),
            "use a cubin assembled with --fmad=false"
        );
        let path = CString::new(path).unwrap();
        let (mut ctx, mut module) = (null_mut(), null_mut());
        let mut functions = [null_mut(); 4];
        unsafe {
            check(cuInit(0));
            check(cuDevicePrimaryCtxRetain(&mut ctx, 0));
            check(cuCtxSetCurrent(ctx));
            check(cuModuleLoad(&mut module, path.as_ptr()));
            for (f, name) in functions.iter_mut().zip([c"xyp3_dist", c"ktp3", c"srce", c"ulev"]) {
                check(cuModuleGetFunction(f, module, name.as_ptr()));
            }
        }
        Self {
            exchange: None,
            module,
            functions,
            sources: std::array::from_fn(|_| Buffer::default()),
            transport: std::array::from_fn(|_| Buffer::default()),
            implicit: std::array::from_fn(|_| Buffer::default()),
            buffers: [45, 26, 56, 9].map(|n| (0..n).map(|_| Buffer::default()).collect()),
            tables: [false; 3], boundary_bound: false,
            va: Buffer::default(),
            xy: [0; 3],
            dispatches: 0,
            up: 0,
            down: 0,
        }
    }

    fn upload(&mut self, va: &[f32]) {
        self.va.allocate(size_of_val(va));
        unsafe {
            check(cuMemcpyHtoD_v2(
                self.va.ptr,
                va.as_ptr().cast(),
                self.va.size,
            ))
        };
        self.up += self.va.size;
    }

    fn zero_spectrum(&mut self, offset: usize, len: usize) {
        let offset = offset * size_of::<f32>();
        assert!(offset + len * size_of::<f32>() <= self.va.size);
        unsafe { check(cuMemsetD32_v2(self.va.ptr + offset as u64, 0, len)) };
    }

    fn download(&mut self, va: &mut [f32]) {
        self.va.read(va);
        self.down += size_of_val(va);
    }

    fn put(&mut self, w: Which, i: usize, data: &[u8]) {
        if matches!(w, Which::Xyp3) && (1..=2).contains(&i) {
            // CUDA passes comps, yfirst and dtg by value.
            let dst = if i == 1 {
                &mut self.xy[..2]
            } else {
                &mut self.xy[2..]
            };
            assert_eq!(data.len(), size_of_val(dst));
            for (scalar, word) in dst.iter_mut().zip(data.chunks_exact(4)) {
                *scalar = u32::from_ne_bytes(word.try_into().unwrap());
            }
        } else {
            self.buffers[w as usize][i].write(data);
        }
    }

    fn scratch(&mut self, w: Which, i: usize, size: usize) {
        self.buffers[w as usize][i].allocate(size);
    }

    fn get<T>(&self, w: Which, i: usize, out: &mut [T]) {
        self.buffers[w as usize][i].read(out);
    }

    fn run(&mut self, w: Which, n: usize) {
        if n == 0 {
            return;
        }
        // rust/gpu-cuda/kernels/src/lib.rs. References are pointers, slices
        // are pointer/element-count pairs. SRCE sizes its scratch internally.
        let k = w as usize;
        let mut words = Vec::with_capacity(83);
        for (i, slot) in self.buffers[k].iter().enumerate() {
            if k == 0 && i == 1 {
                words.extend(self.xy.map(u64::from));
                continue;
            }
            if k == 0 && i == 2 {
                continue;
            }
            let b = if i == [40, 14, 26, 8][k] { &self.va } else { slot };
            assert_ne!(b.ptr, 0);
            words.push(b.ptr);
            if i == 0 || (k == 2 && i >= 26 && i != 53 && i != 54) {
                continue;
            }
            let width = match (w, i) {
                (Which::Ktp3, 1) => size_of::<Ktp3Point>(),
                (Which::Srce, 23) => size_of::<SrcePoint>(),
                _ => 4,
            };
            words.push((b.size / width) as u64);
        }
        if k == 0 {
            words.push(self.exchange.as_ref().map_or(0, |x| x.owned.ptr));
        }
        assert_eq!(words.len(), [89, 51, 83, 17][k]);
        let mut args: Vec<Handle> = words
            .iter_mut()
            .map(|x| std::ptr::from_mut(x).cast())
            .collect();
        unsafe {
            check(cuLaunchKernel(
                self.functions[k],
                n.div_ceil(64) as u32,
                1,
                1,
                64,
                1,
                1,
                0,
                null_mut(),
                args.as_mut_ptr(),
                null_mut(),
            ));
            check(cuCtxSynchronize());
        }
        self.dispatches += 1;
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            drop(self.exchange.take());
            for b in self
                .buffers
                .iter()
                .flatten()
                .chain(&self.implicit)
                .chain(&self.transport)
                .chain(&self.sources)
                .chain([&self.va])
            {
                if b.ptr != 0 {
                    cuMemFree_v2(b.ptr);
                }
            }
            cuModuleUnload(self.module);
            cuDevicePrimaryCtxRelease_v2(0);
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let cubin = args.next().expect("cubin");
    let dir = args.next().expect("case directory");
    #[cfg(not(feature = "mpi"))]
    for key in ["OMPI_COMM_WORLD_SIZE", "PMI_SIZE"] {
        if std::env::var(key).ok().and_then(|s| s.parse::<usize>().ok()).is_some_and(|n| n > 1) {
            panic!("build with cuda,mpi before launching multiple ranks");
        }
    }
    let (m, r) = read_case(&dir);
    let mut gpu = Gpu::new(&cubin);
    let par = ww3_host::shel::par::Par::init();
    if par.size() > 1 && m.gtype != 3 {
        ww3_host::shel::run_device_ranks(&m, r, &dir, &par, &mut gpu);
    } else if par.size() > 1 {
        #[cfg(feature = "pdlib-mpi")]
        ww3_host::shel::implicit::run_distributed(&m, r, &dir, &par, &mut gpu);
        #[cfg(not(feature = "pdlib-mpi"))]
        panic!("build with pdlib-mpi for distributed PDLIB");
    } else if m.gtype == 3 {
        ww3_host::shel::implicit::run(&m, r, &dir, &mut gpu)
    } else {
        run(&m, r, &dir, Some(&mut gpu))
    }
    println!(
        "{} CUDA dispatches, VA bytes up {}, down {}",
        gpu.dispatches, gpu.up, gpu.down
    );
}
