//! 显卡跑分(wgpu,只走 DX12)。
//!
//! - 计算:compute shader 里跑 FP32 FMA 循环,按完成的浮点运算量算 GFLOPS
//! - 渲染:离屏 1920×1080,大量实例化方块 + 简单光照,固定时长内数完成了多少帧
//!
//! 没有可用显卡(或不支持 DX12)时整项跳过,不崩溃。

use crate::runner::{Reporter, SubSpec, measure};
use crate::{BenchOptions, CancelToken, Category, CategoryResult, Timing};
use serde::Serialize;
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

pub const SUBTESTS: [SubSpec; 2] = [
    SubSpec {
        id: "gpu.compute",
        name: "通用计算",
        unit: "GFLOPS",
        lower_is_better: false,
    },
    SubSpec {
        id: "gpu.render",
        name: "3D 渲染",
        unit: "FPS",
        lower_is_better: false,
    },
];

/// 可选的显卡
#[derive(Serialize, Clone, Debug)]
pub struct Adapter {
    pub index: usize,
    pub name: String,
    /// `独立显卡` / `集成显卡` / `虚拟显卡` / `其他`
    pub kind: String,
    pub discrete: bool,
}

fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        // 系统自带的 FXC 编译器,不需要随包带 dxcompiler.dll
        backend_options: wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                shader_compiler: wgpu::Dx12Compiler::Fxc,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// 列出可用于跑分的显卡(排除软件渲染器)
pub fn list_adapters() -> Vec<Adapter> {
    adapters(&instance())
        .iter()
        .enumerate()
        .map(|(index, a)| {
            let info = a.get_info();
            let (kind, discrete) = match info.device_type {
                wgpu::DeviceType::DiscreteGpu => ("独立显卡", true),
                wgpu::DeviceType::IntegratedGpu => ("集成显卡", false),
                wgpu::DeviceType::VirtualGpu => ("虚拟显卡", false),
                _ => ("其他", false),
            };
            Adapter {
                index,
                name: info.name.trim().to_string(),
                kind: kind.into(),
                discrete,
            }
        })
        .collect()
}

fn adapters(instance: &wgpu::Instance) -> Vec<wgpu::Adapter> {
    let mut list: Vec<wgpu::Adapter> =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
            .into_iter()
            .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
            .collect();
    // 同一块卡可能被列多次(虚拟显示器驱动),按 厂商+设备 去重
    let mut seen = Vec::new();
    list.retain(|a| {
        let i = a.get_info();
        let key = (i.vendor, i.device, i.name.clone());
        if seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    list
}

fn skipped(reason: impl Into<String>) -> CategoryResult {
    CategoryResult {
        category: Category::Gpu,
        name: Category::Gpu.name().into(),
        subtests: Vec::new(),
        score: None,
        skipped: Some(reason.into()),
        detail: None,
    }
}

pub fn run(
    opts: &BenchOptions,
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    rep.stage("初始化显卡", 0.0);
    let instance = instance();
    let mut list = adapters(&instance);
    if list.is_empty() {
        return Ok(skipped("没有找到支持 DX12 的显卡"));
    }
    // 默认选独显,没有独显就第一块
    let index = opts
        .gpu_index
        .filter(|&i| i < list.len())
        .or_else(|| {
            list.iter()
                .position(|a| a.get_info().device_type == wgpu::DeviceType::DiscreteGpu)
        })
        .unwrap_or(0);
    let adapter = list.swap_remove(index);
    let name = adapter.get_info().name.trim().to_string();

    let (device, queue) =
        match pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("furnace"),
            ..Default::default()
        })) {
            Ok(dq) => dq,
            Err(e) => return Ok(skipped(format!("显卡 {name} 初始化失败:{e}"))),
        };
    let gpu = Gpu { device, queue };

    let compute = gpu.compute_setup();
    let compute_sub = measure(SUBTESTS[0], timing, cancel, rep, |d| {
        Ok(gpu.compute_gflops(&compute, d, cancel))
    })?;
    let render = gpu.render_setup();
    let render_sub = measure(SUBTESTS[1], timing, cancel, rep, |d| {
        Ok(gpu.render_fps(&render, d, cancel))
    })?;
    cancel.check()?;

    Ok(CategoryResult {
        category: Category::Gpu,
        name: Category::Gpu.name().into(),
        subtests: vec![compute_sub, render_sub],
        score: None,
        skipped: None,
        detail: Some(name),
    })
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

// ---------------------------------------------------------------- 计算

/// 每个工作组的线程数
const WG_SIZE: u32 = 256;
/// 一次派发多少个工作组
const WG_COUNT: u32 = 4096;
/// 每个线程的循环次数
const ITERS: u32 = 512;
/// 每次循环的浮点运算数:8 段 × 4 条链 × vec4 × FMA 算 2 次
const FLOPS_PER_ITER: u64 = 8 * 4 * 4 * 2;

const COMPUTE_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let seed = f32(id.x) * 1e-7;
    var x = vec4<f32>(seed, 0.1, 0.2, 0.3);
    var y = x + vec4<f32>(0.5);
    var z = x + vec4<f32>(0.25);
    var w = x + vec4<f32>(0.75);
    let m = vec4<f32>(0.9999, 0.9998, 0.9997, 0.9996);
    let a = vec4<f32>(1e-4, 2e-4, 3e-4, 4e-4);
    for (var i = 0u; i < ITERSu; i = i + 1u) {
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
        x = fma(x, m, a); y = fma(y, m, a); z = fma(z, m, a); w = fma(w, m, a);
    }
    out[id.x] = x + y + z + w;
}
"#;

struct ComputeSetup {
    pipeline: wgpu::ComputePipeline,
    bind_group: wgpu::BindGroup,
}

/// 每次提交多少次派发,再等 GPU 做完
const DISPATCHES_PER_SUBMIT: u32 = 4;

impl Gpu {
    fn compute_setup(&self) -> ComputeSetup {
        let source = COMPUTE_WGSL.replace("ITERS", &ITERS.to_string());
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("fma"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("fma"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fma-out"),
            size: u64::from(WG_SIZE * WG_COUNT) * 16,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fma"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        ComputeSetup {
            pipeline,
            bind_group,
        }
    }

    /// 等某次提交做完;None 表示等全部做完
    fn wait(&self, index: Option<wgpu::SubmissionIndex>) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: index,
            timeout: Some(Duration::from_secs(30)),
        });
    }

    fn compute_gflops(
        &self,
        setup: &ComputeSetup,
        duration: Duration,
        cancel: &CancelToken,
    ) -> f64 {
        let flops_per_dispatch =
            u64::from(WG_SIZE) * u64::from(WG_COUNT) * u64::from(ITERS) * FLOPS_PER_ITER;
        let start = Instant::now();
        let mut dispatches = 0u64;
        // 始终有两批在 GPU 上排队:提交下一批之后才等上一批,GPU 不会因为等 CPU 提交而空转
        let mut prev: Option<wgpu::SubmissionIndex> = None;
        while start.elapsed() < duration && !cancel.is_cancelled() {
            let mut enc = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                pass.set_pipeline(&setup.pipeline);
                pass.set_bind_group(0, &setup.bind_group, &[]);
                for _ in 0..DISPATCHES_PER_SUBMIT {
                    pass.dispatch_workgroups(WG_COUNT, 1, 1);
                }
            }
            let index = self.queue.submit([enc.finish()]);
            if let Some(p) = prev.replace(index) {
                self.wait(Some(p));
            }
            dispatches += u64::from(DISPATCHES_PER_SUBMIT);
        }
        self.wait(None);
        (dispatches * flops_per_dispatch) as f64 / start.elapsed().as_secs_f64() / 1e9
    }
}

// ---------------------------------------------------------------- 渲染

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
/// 方块数量:每边 GRID 个,铺成一个立方阵
const GRID: u32 = 64;
const INSTANCES: u32 = GRID * GRID * GRID;
/// 每次提交几帧再等
const FRAMES_PER_SUBMIT: u32 = 4;

const RENDER_WGSL: &str = r#"
struct Globals { time: f32, grid: f32, aspect: f32, _pad: f32 };
@group(0) @binding(0) var<uniform> g: Globals;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) world: vec3<f32>,
};

fn rot_y(a: f32) -> mat3x3<f32> {
    let c = cos(a); let s = sin(a);
    return mat3x3<f32>(vec3<f32>(c, 0.0, -s), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(s, 0.0, c));
}
fn rot_x(a: f32) -> mat3x3<f32> {
    let c = cos(a); let s = sin(a);
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, c, s), vec3<f32>(0.0, -s, c));
}

@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @builtin(instance_index) id: u32) -> VsOut {
    let gi = u32(g.grid);
    let cell = vec3<f32>(f32(id % gi), f32((id / gi) % gi), f32(id / (gi * gi)));
    let center = (cell - vec3<f32>(g.grid * 0.5)) * 2.2;
    // 每个方块自己转,整个方阵也慢慢转
    let spin = rot_y(g.time * 1.3 + f32(id) * 0.37) * rot_x(g.time * 0.7 + f32(id) * 0.11);
    let world_r = rot_y(g.time * 0.25);
    let local = spin * (p * 0.8);
    let world = world_r * (center + local);
    let normal = world_r * (spin * n);

    // 相机放在方阵外面看向中心,透视投影手写
    let eye = vec3<f32>(0.0, 20.0, -g.grid * 2.4);
    let fwd = normalize(-eye);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let rel = world - eye;
    let view = vec3<f32>(dot(rel, right), dot(rel, up), dot(rel, fwd));
    let f = 1.0 / tan(0.5 * 0.9);
    let near = 0.5; let far = 400.0;
    let clip = vec4<f32>(
        view.x * f / g.aspect,
        view.y * f,
        view.z * far / (far - near) - far * near / (far - near),
        view.z);

    var out: VsOut;
    out.pos = clip;
    out.normal = normal;
    out.color = 0.4 + 0.6 * fract(cell / g.grid + vec3<f32>(0.0, 0.33, 0.66));
    out.world = world;
    return out;
}

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(i.normal);
    // 三盏灯的漫反射 + 高光,给片元着色器一点活干
    var light = vec3<f32>(0.08);
    let lights = array<vec3<f32>, 3>(
        vec3<f32>(0.6, 0.8, -0.3), vec3<f32>(-0.7, 0.2, -0.5), vec3<f32>(0.1, -0.9, 0.4));
    let colors = array<vec3<f32>, 3>(
        vec3<f32>(1.0, 0.55, 0.25), vec3<f32>(0.4, 0.6, 1.0), vec3<f32>(0.9, 0.9, 0.8));
    let view_dir = normalize(vec3<f32>(0.0, 20.0, -g.grid * 2.4) - i.world);
    for (var k = 0; k < 3; k = k + 1) {
        let l = normalize(lights[k]);
        let diff = max(dot(n, l), 0.0);
        let h = normalize(l + view_dir);
        let spec = pow(max(dot(n, h), 0.0), 32.0);
        light = light + colors[k] * (diff + 0.5 * spec);
    }
    return vec4<f32>(i.color * light, 1.0);
}
"#;

struct RenderSetup {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    vertex_count: u32,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// 单位立方体:36 个顶点,每个顶点 位置(3) + 法线(3)
fn cube_vertices() -> Vec<f32> {
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ];
    let mut v = Vec::with_capacity(36 * 6);
    for (n, u, w) in faces {
        let corner = |su: f32, sw: f32| {
            [
                n[0] + u[0] * su + w[0] * sw,
                n[1] + u[1] * su + w[1] * sw,
                n[2] + u[2] * su + w[2] * sw,
            ]
        };
        let quad = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        for p in quad {
            v.extend_from_slice(&[p[0] * 0.5, p[1] * 0.5, p[2] * 0.5]);
            v.extend_from_slice(&n);
        }
    }
    v
}

fn f32_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

impl Gpu {
    fn render_setup(&self) -> RenderSetup {
        let d = &self.device;
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cubes"),
            source: wgpu::ShaderSource::Wgsl(RENDER_WGSL.into()),
        });
        let verts = cube_vertices();
        let vertices = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube"),
            contents: &f32_bytes(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = |label, format, usage| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: WIDTH,
                    height: HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let color = target("color", format, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let depth = target(
            "depth",
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );

        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cubes"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind_group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        RenderSetup {
            pipeline,
            vertices,
            vertex_count: (verts.len() / 6) as u32,
            uniform,
            bind_group,
            color,
            depth,
        }
    }

    fn render_fps(&self, s: &RenderSetup, duration: Duration, cancel: &CancelToken) -> f64 {
        let start = Instant::now();
        let mut frames = 0u64;
        let mut prev: Option<wgpu::SubmissionIndex> = None;
        while start.elapsed() < duration && !cancel.is_cancelled() {
            let mut last = None;
            for _ in 0..FRAMES_PER_SUBMIT {
                // 动画按帧号走,不按真实时间,保证每台机器画的是同一串画面
                let t = frames as f32 / 60.0;
                let globals = [t, GRID as f32, WIDTH as f32 / HEIGHT as f32, 0.0];
                self.queue.write_buffer(&s.uniform, 0, &f32_bytes(&globals));
                let mut enc = self
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                {
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("frame"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &s.color,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.06,
                                    g: 0.05,
                                    b: 0.05,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &s.depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
                    pass.set_pipeline(&s.pipeline);
                    pass.set_bind_group(0, &s.bind_group, &[]);
                    pass.set_vertex_buffer(0, s.vertices.slice(..));
                    pass.draw(0..s.vertex_count, 0..INSTANCES);
                }
                last = Some(self.queue.submit([enc.finish()]));
                frames += 1;
            }
            if let Some(p) = std::mem::replace(&mut prev, last) {
                self.wait(Some(p));
            }
        }
        self.wait(None);
        frames as f64 / start.elapsed().as_secs_f64()
    }
}
