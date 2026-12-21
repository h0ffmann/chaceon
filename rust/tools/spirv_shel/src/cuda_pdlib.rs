// SPDX-License-Identifier: MPL-2.0
//! Host bindings for the Rust-CUDA PDLIB block solver.
use super::*;

impl ww3_host::pdlib::Solver for Gpu {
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
        for (buf, len) in self.implicit[12..].iter_mut().zip([n * 4, ns * 4, 4]) {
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
