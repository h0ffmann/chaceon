// SPDX-License-Identifier: MPL-2.0
//! Device packing for W3GATH, W3SCAT and PDLIB halo exchange.
use super::*;
use ww3_host::shel::{
    DeviceExchange,
    par::{Layout, Par},
};

struct Part {
    counts: Vec<usize>,
    indices: Buffer,
    packed: Buffer,
    host: Vec<f32>,
}

impl Part {
    fn new(comm: &Par, layout: &Layout, nspec: usize, points: bool) -> Self {
        let me = comm.rank();
        let mut counts = Vec::with_capacity(comm.size());
        let mut indices = Vec::new();
        for peer in 0..comm.size() {
            let start = indices.len();
            if peer != me {
                let (pr, sr) = if points { (me, peer) } else { (peer, me) };
                for &sea in &layout.pts[pr] {
                    for &spec in &layout.specs[sr] {
                        indices.push(
                            u32::try_from((sea - 1) * nspec + spec).expect("VA index exceeds u32"),
                        );
                    }
                }
            }
            counts.push(indices.len() - start);
        }
        Self::from_indices(counts, indices)
    }

    fn halo(nodes: &[usize], nspec: usize) -> Self {
        let indices = nodes
            .iter()
            .flat_map(|&node| {
                (0..nspec)
                    .map(move |k| u32::try_from(node * nspec + k).expect("VA index exceeds u32"))
            })
            .collect();
        Self::from_indices(Vec::new(), indices)
    }

    fn from_indices(counts: Vec<usize>, indices: Vec<u32>) -> Self {
        let mut map = Buffer::default();
        map.write(bindings::bytes(&indices));
        let mut packed = Buffer::default();
        packed.allocate(indices.len() * size_of::<f32>());
        Self {
            counts,
            indices: map,
            packed,
            host: vec![0.; indices.len()],
        }
    }

    fn transfer(&mut self, fun: Handle, va: &Buffer, unpack: bool) -> usize {
        if self.host.is_empty() {
            return 0;
        }
        if unpack {
            self.packed.write(bindings::bytes(&self.host));
        }
        let mut words = [
            va.ptr,
            self.indices.ptr,
            self.packed.ptr,
            self.host.len() as u64,
            unpack as u64,
        ];
        let mut args = words.each_mut().map(|n| std::ptr::from_mut(n).cast());
        unsafe {
            check(cuLaunchKernel(
                fun,
                self.host.len().div_ceil(128) as u32,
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
        if !unpack {
            self.packed.read(&mut self.host);
        }
        self.packed.size
    }
}

pub(super) struct Exchange {
    pub(super) owned: Buffer,
    points: Part,
    columns: Part,
    fun: Handle,
}

impl Exchange {
    fn new(module: Handle, comm: &Par, layout: &Layout, nspec: usize) -> Self {
        let fun = transpose_kernel(module);
        let mut mask = vec![0u32; nspec];
        for &i in &layout.specs[comm.rank()] {
            mask[i] = 1;
        }
        let mut owned = Buffer::default();
        owned.write(bindings::bytes(&mask));
        Self {
            owned,
            points: Part::new(comm, layout, nspec, true),
            columns: Part::new(comm, layout, nspec, false),
            fun,
        }
    }
}

fn transpose_kernel(module: Handle) -> Handle {
    let mut fun = null_mut();
    unsafe {
        check(cuModuleGetFunction(
            &mut fun,
            module,
            c"transpose_va".as_ptr(),
        ))
    };
    fun
}

impl Drop for Part {
    fn drop(&mut self) {
        unsafe {
            cuMemFree_v2(self.indices.ptr);
            cuMemFree_v2(self.packed.ptr);
        }
    }
}

impl Drop for Exchange {
    fn drop(&mut self) {
        unsafe {
            cuMemFree_v2(self.owned.ptr);
        }
    }
}

pub(super) struct HaloBuffers {
    send: Part,
    recv: Part,
    fun: Handle,
}

impl HaloBuffers {
    pub(super) fn new(module: Handle, h: &dyn ww3_host::pdlib::Halo, nspec: usize) -> Self {
        Self {
            send: Part::halo(h.outgoing(), nspec),
            recv: Part::halo(h.incoming(), nspec),
            fun: transpose_kernel(module),
        }
    }

    pub(super) fn sync(&mut self, gpu: &mut Gpu, h: &dyn ww3_host::pdlib::Halo) {
        // Multiple peers can request the same owned node. Each received node
        // has a single owner, so unpack writes disjoint spectral bins.
        gpu.down += self.send.transfer(self.fun, &gpu.implicit[11], false);
        h.sync_packed(&self.send.host, &mut self.recv.host);
        gpu.up += self.recv.transfer(self.fun, &gpu.implicit[11], true);
        gpu.dispatches +=
            usize::from(!self.send.host.is_empty()) + usize::from(!self.recv.host.is_empty());
    }
}

impl DeviceExchange for Gpu {
    fn transpose(&mut self, comm: &Par, layout: &Layout, nspec: usize, scatter: bool) {
        let x = self
            .exchange
            .get_or_insert_with(|| Exchange::new(self.module, comm, layout, nspec));
        let (send, recv) = if scatter {
            (&mut x.columns, &mut x.points)
        } else {
            (&mut x.points, &mut x.columns)
        };
        self.down += send.transfer(x.fun, &self.va, false);
        comm.alltoallv(&send.host, &send.counts, &mut recv.host, &recv.counts);
        self.up += recv.transfer(x.fun, &self.va, true);
        self.dispatches += usize::from(!send.host.is_empty()) + usize::from(!recv.host.is_empty());
    }
}
