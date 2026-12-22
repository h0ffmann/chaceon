// SPDX-License-Identifier: MPL-2.0
//! Runs a case with `W3XYP3`, `W3KTP3` and `W3SRCE` in the SPIR-V that rust-gpu built, and `VA` resident in
//! one device buffer. It only accepts a CPU Vulkan implementation: `AGENTS.md`, "Running on the GPU".
//! Usage: spirv_shel <spv> <case directory>.

use ash::vk;
use std::ffi::CStr;
use ww3_host::nml::read_case;
use ww3_host::shel::run;
mod bindings;
use bindings::Which;
use ww3_kernels::real::Real;

struct Buffer {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: usize,
    map: *mut u8,
}

/// One compute pipeline and its storage buffers, which grow when a call needs more.
struct Pipe {
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    set: vk::DescriptorSet,
    buffers: Vec<Option<Buffer>>,
}

struct Gpu {
    device: ash::Device,
    memory: vk::PhysicalDeviceMemoryProperties,
    queue: vk::Queue,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    xyp3: Pipe,
    ktp3: Pipe,
    srce: Pipe,
    ulev: Pipe,
    va: Option<Buffer>,
    /// Tables that only need one upload, by pipeline.
    tables: [bool; 3],
    boundary_bound: bool,
    dispatches: u64,
    /// `VA` bytes moved, host to device and device to host.
    up: u64,
    down: u64,
}

unsafe fn pipe(device: &ash::Device, module: vk::ShaderModule, name: &CStr, n: u32) -> Pipe {
    unsafe {
        let bindings: Vec<_> = (0..n)
            .map(|i| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        let dsl = device
            .create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings), None)
            .unwrap();
        let layouts = [dsl];
        let layout = device
            .create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts), None)
            .unwrap();
        let stage =
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(name);
        let pipeline = device
            .create_compute_pipelines(
                vk::PipelineCache::null(),
                &[vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout)],
                None,
            )
            .unwrap()[0];
        let sizes = [vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: n }];
        let pool = device
            .create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes), None)
            .unwrap();
        let set = device
            .allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts),
            )
            .unwrap()[0];
        Pipe { pipeline, layout, set, buffers: (0..n).map(|_| None).collect() }
    }
}

impl Gpu {
    fn new(code: &[u8]) -> Self {
        let words: Vec<u32> = code.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        unsafe {
            let entry = ash::Entry::load().expect("Vulkan loader");
            let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
            let instance = entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None).unwrap();
            let phys = instance
                .enumerate_physical_devices()
                .unwrap()
                .into_iter()
                .find(|d| instance.get_physical_device_properties(*d).device_type == vk::PhysicalDeviceType::CPU)
                .expect("no CPU Vulkan implementation: this tool never runs on a GPU");
            let props = instance.get_physical_device_properties(phys);
            println!("device   {}", CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy());
            let family = instance
                .get_physical_device_queue_family_properties(phys)
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE))
                .unwrap() as u32;
            let features = vk::PhysicalDeviceFeatures::default().shader_float64(true).shader_int64(true);
            let priorities = [1.0];
            let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&priorities)];
            let device = instance
                .create_device(phys, &vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_features(&features), None)
                .unwrap();
            let memory = instance.get_physical_device_memory_properties(phys);
            let module = device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None).unwrap();
            let xyp3 = pipe(&device, module, c"xyp3_bnd", 45);
            let ktp3 = pipe(&device, module, c"ktp3", 26);
            let srce = pipe(&device, module, c"srce", 56);
            let ulev = pipe(&device, module, c"ulev", 9);
            let pool = device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(family)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .unwrap();
            let cmd = device
                .allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1))
                .unwrap()[0];
            let fence = device.create_fence(&vk::FenceCreateInfo::default(), None).unwrap();
            let queue = device.get_device_queue(family, 0);
            Self { device, memory, queue, cmd, fence, xyp3, ktp3, srce, ulev, va: None, tables: [false; 3], boundary_bound: false, dispatches: 0, up: 0, down: 0 }
        }
    }

    /// A host-visible storage buffer.
    unsafe fn make(device: &ash::Device, memory: &vk::PhysicalDeviceMemoryProperties, size: usize) -> Buffer {
        unsafe {
            let info = vk::BufferCreateInfo::default().size(size as u64).usage(vk::BufferUsageFlags::STORAGE_BUFFER);
            let buffer = device.create_buffer(&info, None).unwrap();
            let req = device.get_buffer_memory_requirements(buffer);
            let wanted = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let index = (0..memory.memory_type_count)
                .find(|t| {
                    req.memory_type_bits & (1 << t) != 0 && memory.memory_types[*t as usize].property_flags.contains(wanted)
                })
                .unwrap();
            let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(index);
            let mem = device.allocate_memory(&alloc, None).unwrap();
            device.bind_buffer_memory(buffer, mem, 0).unwrap();
            let map = device.map_memory(mem, 0, req.size, vk::MemoryMapFlags::empty()).unwrap().cast();
            Buffer { buffer, memory: mem, size, map }
        }
    }

    unsafe fn bind(device: &ash::Device, set: vk::DescriptorSet, i: usize, buffer: vk::Buffer, size: usize) {
        unsafe {
            let info = [vk::DescriptorBufferInfo { buffer, offset: 0, range: size as u64 }];
            let write = vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(i as u32)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&info);
            device.update_descriptor_sets(&[write], &[]);
        }
    }

    /// Makes binding `i` at least `size` bytes, and rebinds it when it grew.
    unsafe fn slot(device: &ash::Device, memory: &vk::PhysicalDeviceMemoryProperties, p: &mut Pipe, i: usize, size: usize) -> *mut u8 {
        unsafe {
            if p.buffers[i].as_ref().is_none_or(|b| b.size < size) {
                if let Some(b) = p.buffers[i].take() {
                    device.destroy_buffer(b.buffer, None);
                    device.free_memory(b.memory, None);
                }
                let b = Self::make(device, memory, size);
                Self::bind(device, p.set, i, b.buffer, size);
                p.buffers[i] = Some(b);
            }
            p.buffers[i].as_ref().unwrap().map
        }
    }

    /// The one resident `VA`, bound into all four pipelines.
    fn va_bind(&mut self, size: usize) {
        if self.va.is_some() {
            return;
        }
        unsafe {
            let b = Self::make(&self.device, &self.memory, size);
            Self::bind(&self.device, self.xyp3.set, 40, b.buffer, size);
            Self::bind(&self.device, self.ktp3.set, 14, b.buffer, size);
            Self::bind(&self.device, self.srce.set, 26, b.buffer, size);
            Self::bind(&self.device, self.ulev.set, 8, b.buffer, size);
            self.va = Some(b);
        }
    }

    fn pipe_of(&mut self, w: Which) -> &mut Pipe {
        match w {
            Which::Xyp3 => &mut self.xyp3,
            Which::Ktp3 => &mut self.ktp3,
            Which::Srce => &mut self.srce,
            Which::Ulev => &mut self.ulev,
        }
    }

    fn put(&mut self, w: Which, i: usize, data: &[u8]) {
        let (device, memory) = (self.device.clone(), self.memory);
        let p = self.pipe_of(w);
        unsafe {
            let map = Self::slot(&device, &memory, p, i, data.len().max(4));
            std::ptr::copy_nonoverlapping(data.as_ptr(), map, data.len());
        }
    }

    fn scratch(&mut self, w: Which, i: usize, size: usize) {
        let (device, memory) = (self.device.clone(), self.memory);
        let p = self.pipe_of(w);
        unsafe {
            Self::slot(&device, &memory, p, i, size.max(4));
        }
    }

    fn get<T>(&mut self, w: Which, i: usize, out: &mut [T]) {
        let p = self.pipe_of(w);
        let b = p.buffers[i].as_ref().unwrap();
        unsafe { std::ptr::copy_nonoverlapping(b.map, out.as_mut_ptr().cast::<u8>(), size_of_val(out)) }
    }

    fn run(&mut self, w: Which, n: usize) {
        let (cmd, queue, fence) = (self.cmd, self.queue, self.fence);
        let d = self.device.clone();
        let p = self.pipe_of(w);
        let (pipeline, layout, set) = (p.pipeline, p.layout, p.set);
        unsafe {
            d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).unwrap();
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default()).unwrap();
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::COMPUTE, layout, 0, &[set], &[]);
            d.cmd_dispatch(cmd, n.div_ceil(64) as u32, 1, 1);
            d.end_command_buffer(cmd).unwrap();
            let cmds = [cmd];
            d.queue_submit(queue, &[vk::SubmitInfo::default().command_buffers(&cmds)], fence).unwrap();
            d.wait_for_fences(&[fence], true, u64::MAX).unwrap();
            d.reset_fences(&[fence]).unwrap();
        }
        self.dispatches += 1;
    }
}

impl Gpu {
    fn upload(&mut self, va: &[Real]) {
        self.va_bind(size_of_val(va));
        let b = self.va.as_ref().unwrap();
        unsafe { std::ptr::copy_nonoverlapping(va.as_ptr().cast::<u8>(), b.map, size_of_val(va)) };
        self.up += size_of_val(va) as u64;
    }

    fn zero_spectrum(&mut self, offset: usize, len: usize) {
        let b = self.va.as_ref().unwrap();
        let offset = offset * size_of::<Real>();
        let bytes = len * size_of::<Real>();
        assert!(offset + bytes <= b.size);
        unsafe { b.map.add(offset).write_bytes(0, bytes) };
    }

    fn download(&mut self, va: &mut [Real]) {
        let b = self.va.as_ref().unwrap();
        unsafe { std::ptr::copy_nonoverlapping(b.map, va.as_mut_ptr().cast::<u8>(), size_of_val(va)) };
        self.down += size_of_val(va) as u64;
    }
}

impl ww3_host::shel::DeviceExchange for Gpu {}

fn main() {
    let mut args = std::env::args().skip(1);
    let (spv, dir) = (args.next().expect("spv"), args.next().expect("case directory"));
    let mut gpu = Gpu::new(&std::fs::read(&spv).unwrap());
    let (m, r) = read_case(&dir);
    run(&m, r, &dir, Some(&mut gpu));
    println!("{} dispatches", gpu.dispatches);
    println!("VA moved: {} bytes to the device, {} bytes to the host", gpu.up, gpu.down);
}
