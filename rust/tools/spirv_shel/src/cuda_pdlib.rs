// SPDX-License-Identifier: MPL-2.0
//! Host bindings for the Rust-CUDA PDLIB block solver.
use super::*;

// pdlib_solve owns these allocations. Assembly kernels borrow the same
// device pointers, so no matrix or RHS crosses the host boundary.
const MATRIX: usize = 8;
const RHS: usize = 9;
const VA: usize = 11;

impl Gpu {
    fn pdlib_action(&mut self, len: usize, mut mode: u32) {
        let mut fun = null_mut();
        let mut args: [Handle; 7] = [
            std::ptr::from_mut(&mut self.transport[0].ptr).cast(),
            std::ptr::from_mut(&mut self.sources[4].ptr).cast(),
            std::ptr::from_mut(&mut self.sources[8].ptr).cast(),
            std::ptr::from_mut(&mut self.sources[9].ptr).cast(),
            std::ptr::from_mut(&mut self.transport[7].ptr).cast(),
            std::ptr::from_mut(&mut self.implicit[VA].ptr).cast(),
            std::ptr::from_mut(&mut mode).cast(),
        ];
        unsafe {
            check(cuModuleGetFunction(
                &mut fun,
                self.module,
                c"pdlib_action".as_ptr(),
            ));
            check(cuLaunchKernel(
                fun,
                len.div_ceil(128) as u32,
                1,
                1,
                128,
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

impl ww3_host::pdlib::Solver for Gpu {
    fn device_action(&self) -> bool {
        true
    }

    fn sources(
        &mut self,
        d: &ww3_host::pdlib::Domain,
        m: &ww3_host::moddef::ModDef,
        dt: f32,
        va: &[f32],
        matrix: &mut [f32],
        rhs: &mut [f32],
    ) {
        use bindings::bytes;
        let params = [ww3_host::pdlib::source_params(m)];
        let n = d.wet.len();
        let config = [n as u32, dt.to_bits(), m.is_ww3_gpu() as u32];
        let ns = (m.nk * m.nth) as usize;
        self.implicit[VA].write(bytes(va));
        for (slot, len) in [(MATRIX, matrix.len()), (RHS, rhs.len())] {
            let buf = &mut self.implicit[slot];
            buf.allocate(len * size_of::<f32>());
            unsafe { check(cuMemsetD32_v2(buf.ptr, 0, len)) };
        }
        for (buf, data) in self.sources.iter_mut().zip([
            bytes(&params),
            bytes(&config),
            bytes(&m.sig),
            bytes(&m.dden),
            bytes(&d.cg),
            bytes(&d.wn),
            bytes(&d.depth),
            bytes(&d.area),
            bytes(&m.clats),
            &d.wet,
            bytes(ww3_host::pdlib::Domain::status(m)),
            bytes(&d.diagonal),
        ]) {
            buf.write(data);
        }
        let scratch_len = n * (5 * ns + 2 * m.nk as usize);
        self.sources[15].allocate(scratch_len * size_of::<f32>());
        unsafe { check(cuMemsetD32_v2(self.sources[15].ptr, 0, scratch_len)) };
        let mut args = self
            .sources
            .each_mut()
            .map(|b| std::ptr::from_mut(&mut b.ptr).cast());
        for (arg, slot) in [(12, VA), (13, MATRIX), (14, RHS)] {
            args[arg] = std::ptr::from_mut(&mut self.implicit[slot].ptr).cast();
        }
        let mut fun = null_mut();
        unsafe {
            check(cuModuleGetFunction(
                &mut fun,
                self.module,
                c"pdlib_sources".as_ptr(),
            ));
            check(cuLaunchKernel(
                fun,
                (n as u32).div_ceil(128),
                1,
                1,
                128,
                1,
                1,
                0,
                null_mut(),
                args.as_mut_ptr(),
                null_mut(),
            ));
            check(cuCtxSynchronize());
        }
        self.up += size_of_val(va);
        self.dispatches += 1;
    }

    fn transport(
        &mut self,
        d: &ww3_host::pdlib::Domain,
        m: &ww3_host::moddef::ModDef,
        dt: f32,
        va: &[f32],
        _matrix: &mut [f32],
        _rhs: &mut [f32],
    ) {
        use bindings::bytes;
        let config = [
            m.nth as u32,
            m.nk as u32,
            d.wet.len() as u32,
            d.cells.len() as u32,
            dt.to_bits(),
        ];
        for (slot, data) in [
            (0, bytes(&config)),
            (1, bytes(&d.cells)),
            (4, bytes(&m.ecos)),
            (5, bytes(&m.esin)),
            (7, d.directions.as_slice()),
            (13, bytes(&d.cad)),
        ] {
            self.transport[slot].write(data);
        }
        self.pdlib_action(va.len(), 0);
        let mut args = self
            .transport
            .each_mut()
            .map(|b| std::ptr::from_mut(&mut b.ptr).cast());
        // Reuse CG, CLATS, wet flags, status, area and diagonal from sources.
        for (arg, slot) in [(2, 4), (3, 8), (6, 9), (8, 10), (12, 7), (14, 11)] {
            args[arg] = std::ptr::from_mut(&mut self.sources[slot].ptr).cast();
        }
        for (arg, slot) in [(9, VA), (10, MATRIX), (11, RHS)] {
            args[arg] = std::ptr::from_mut(&mut self.implicit[slot].ptr).cast();
        }
        let mut fun = null_mut();
        unsafe {
            check(cuModuleGetFunction(
                &mut fun,
                self.module,
                c"pdlib_transport".as_ptr(),
            ));
            check(cuLaunchKernel(
                fun,
                (config[0] * config[1]).div_ceil(128),
                1,
                1,
                128,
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

    fn partition(
        &mut self,
        s: &ww3_kernels::pdlib::System,
        va: &mut [f32],
        _: &mut [bool],
        sum: &mut [f64],
        stop: &ww3_kernels::pdlib::Stop,
        halo: Option<&mut dyn ww3_host::pdlib::Halo>,
    ) -> usize {
        use bindings::bytes;
        let n = s.area.len();
        let ns = sum.len();
        let mut config = [
            n as u32,
            ns as u32,
            s.nth as u32,
            stop.max_iter as u32,
            s.dt.to_bits(),
            0,
            stop.metocean as u32,
        ];
        let mut wet = s.wet.to_vec();
        if let Some(h) = halo.as_ref() {
            for (i, v) in wet.iter_mut().enumerate() {
                if !h.owns(i) {
                    *v = 0;
                }
            }
        }
        let limits = [stop.difference, stop.percent];
        for (buf, data) in self.implicit.iter_mut().zip([
            bytes(&config),
            bytes(&limits),
            bytes(s.area),
            &wet,
            s.directions,
            bytes(s.offsets),
            bytes(s.columns),
            bytes(s.diagonal),
        ]) {
            buf.write(data);
        }
        // MATRIX, RHS and VA already contain the assembled device system.
        self.implicit[10].write(bytes(s.cad));
        for (buf, len) in self.implicit[12..].iter_mut().zip([n * 4, ns * 8, 4]) {
            buf.allocate(len);
        }

        let mut fun = null_mut();
        unsafe {
            check(cuModuleGetFunction(
                &mut fun,
                self.module,
                c"pdlib_solve".as_ptr(),
            ));
        }
        let mut exchange = halo.map(|h| (cuda_dist::HaloBuffers::new(self.module, h, ns), h));
        let mut iter = 0;
        loop {
            if exchange.is_some() {
                config[5] = iter as u32 + 1;
                self.implicit[0].write(bytes(&config));
            }
            let mut args: Vec<Handle> = self
                .implicit
                .iter_mut()
                .map(|b| std::ptr::from_mut(&mut b.ptr).cast())
                .collect();
            unsafe {
                check(cuLaunchKernel(
                    fun,
                    1,
                    1,
                    1,
                    128,
                    1,
                    1,
                    0,
                    null_mut(),
                    args.as_mut_ptr(),
                    null_mut(),
                ));
                check(cuCtxSynchronize())
            }

            self.dispatches += 1;
            let mut result = [0u32];
            let Some((buffers, h)) = exchange.as_mut() else {
                self.implicit[14].read(&mut result);
                iter = result[0] as usize - 1;
                break;
            };
            buffers.sync(self, *h);
            if iter > stop.max_iter {
                break;
            }
            if iter % 10 == 0 {
                self.implicit[14].read(&mut result);
                if h.count(result[0] as usize) as f64 / n as f64 * 100.
                    <= stop.percent + f32::MIN_POSITIVE as f64
                {
                    break;
                }
            }
            iter += 1;
        }
        self.pdlib_action(va.len(), if exchange.is_some() { 2 } else { 1 });
        self.implicit[VA].read(va);
        self.down += size_of_val(va);
        iter
    }
}
