// SPDX-License-Identifier: MPL-2.0
//! Host bindings for the Rust-CUDA PDLIB block solver.
use super::*;

impl ww3_host::pdlib::Solver for Gpu {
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
        matrix.fill(0.);
        rhs.fill(0.);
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
            bytes(va),
            bytes(matrix),
            bytes(rhs),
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
        self.sources[13].read(matrix);
        self.sources[14].read(rhs);
        self.up += size_of_val(va);
        self.dispatches += 1;
    }

    fn transport(
        &mut self,
        d: &ww3_host::pdlib::Domain,
        m: &ww3_host::moddef::ModDef,
        dt: f32,
        va: &[f32],
        matrix: &mut [f32],
        rhs: &mut [f32],
    ) {
        use bindings::bytes;
        let config = [
            m.nth as u32,
            m.nk as u32,
            d.wet.len() as u32,
            d.cells.len() as u32,
            dt.to_bits(),
        ];
        for (buf, data) in self.transport.iter_mut().zip([
            bytes(&config),
            bytes(&d.cells),
            bytes(&d.cg),
            bytes(&m.clats),
            bytes(&m.ecos),
            bytes(&m.esin),
            &d.wet,
            &d.directions,
            bytes(ww3_host::pdlib::Domain::status(m)),
            bytes(va),
            bytes(matrix),
            bytes(rhs),
            bytes(&d.area),
            bytes(&d.cad),
            bytes(&d.diagonal),
        ]) {
            buf.write(data);
        }
        let mut args = self
            .transport
            .each_mut()
            .map(|b| std::ptr::from_mut(&mut b.ptr).cast());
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
        self.transport[10].read(matrix);
        self.transport[11].read(rhs);
        self.dispatches += 1;
        self.up += size_of_val(va);
    }

    fn partition(
        &mut self,
        s: &ww3_kernels::pdlib::System,
        va: &mut [f32],
        _: &mut [bool],
        sum: &mut [f64],
        stop: &ww3_kernels::pdlib::Stop,
        mut halo: Option<&mut dyn ww3_host::pdlib::Halo>,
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
            bytes(s.matrix),
            bytes(s.rhs),
            bytes(s.cad),
            bytes(va),
        ]) {
            buf.write(data);
        }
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
        let mut iter = 0;
        loop {
            if halo.is_some() {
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
            let Some(h) = halo.as_deref_mut() else {
                self.implicit[14].read(&mut result);
                iter = result[0] as usize - 1;
                break;
            };
            // Only halo columns cross the PCIe bus between Gauss-Seidel sweeps.
            let stride = ns * size_of::<f32>();
            let base = self.implicit[11].ptr;
            for &i in h.outgoing() {
                unsafe {
                    check(cuMemcpyDtoH_v2(
                        va[i * ns..].as_mut_ptr().cast(),
                        base + (i * stride) as u64,
                        stride,
                    ))
                };
                self.down += stride;
            }
            h.sync(va);
            for &i in h.incoming() {
                unsafe {
                    check(cuMemcpyHtoD_v2(
                        base + (i * stride) as u64,
                        va[i * ns..].as_ptr().cast(),
                        stride,
                    ))
                };
                self.up += stride;
            }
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
        self.implicit[11].read(va);
        if halo.is_some() {
            s.mask(va);
        }
        self.up += size_of_val(va);
        self.down += size_of_val(va);
        iter
    }
}
