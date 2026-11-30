//! 显卡跑分(wgpu,只走 DX12)。
//!
//! - 计算:compute shader 里跑 FP32 FMA 循环,按完成的浮点运算量算 GFLOPS
//! - 渲染:离屏 1920×1080,大量实例化方块 + 简单光照,固定时长内数完成了多少帧
//!
//! 每批活按这块卡的速度定量(约 50 毫秒一批),任何显卡上取消都很快生效。
//! 没有可用显卡(或不支持 DX12)、着色器编译失败、显卡报错或设备丢失时整项跳过,不崩溃,
//! 前面测完的结果照留。

use crate::runner::{self, Abort, Reporter, SubSpec, measure};
use crate::{BenchOptions, CancelToken, Category, CategoryResult, Timing};
use serde::Serialize;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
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

pub fn run(
    opts: &BenchOptions,
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    runner::category(Category::Gpu, |r| {
        // 显卡驱动和 wgpu 出什么问题都只让显卡这一项跳过:整个程序不崩,前面测完的结果照留
        catch_unwind(AssertUnwindSafe(|| run_inner(opts, timing, cancel, rep, r))).unwrap_or_else(
            |panic| {
                let msg = panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                Err(Abort::failed(format!("显卡测试出错:{msg}")))
            },
        )
    })
}

fn run_inner(
    opts: &BenchOptions,
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
    r: &mut CategoryResult,
) -> Result<(), Abort> {
    rep.stage("初始化显卡", 0.0);
    let instance = instance();
    let mut list = adapters(&instance);
    if list.is_empty() {
        return Err(Abort::failed("没有找到支持 DX12 的显卡"));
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

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("furnace"),
        ..Default::default()
    }))
    .map_err(|e| Abort::failed(format!("显卡 {name} 初始化失败:{e}")))?;
    r.detail = Some(name);
    let gpu = Gpu::new(device, queue);

    rep.stage("通用计算 · 准备", 0.0);
    let compute = gpu.compute_setup()?;
    let batch = gpu.compute_calibrate(&compute, cancel)?;
    r.subtests
        .push(measure(SUBTESTS[0], timing, cancel, rep, |d| {
            gpu.compute_gflops(&compute, batch, d, cancel)
        })?);

    rep.stage("3D 渲染 · 准备", 0.0);
    let render = gpu.render_setup()?;
    let plan = gpu.render_calibrate(&render, cancel)?;
    r.subtests
        .push(measure(SUBTESTS[1], timing, cancel, rep, |d| {
            gpu.render_fps(&render, plan, d, cancel)
        })?);
    Ok(())
}

/// 每批活的目标用时。弱核显上一批也就这么久,取消最多等两批在途的做完,远不到 1 秒
const BATCH_TARGET: Duration = Duration::from_millis(50);
/// 校准时一次计时至少要跑这么久,不然提交开销占比太大,算出来的速度偏低
const CALIBRATE_MIN: Duration = Duration::from_millis(10);
/// 等一批活做完最多等多久;超过就当显卡出了问题(正常一批只要几十毫秒)
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// 显卡运行中报的第一个错误(没被错误范围接住的错误、设备丢失)。
    /// 不装回调的话 wgpu 遇到这类错误直接 panic
    fault: Arc<Mutex<Option<String>>>,
}

impl Gpu {
    fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let fault: Arc<Mutex<Option<String>>> = Arc::default();
        let record = |fault: &Arc<Mutex<Option<String>>>, msg: String| {
            if let Ok(mut slot) = fault.lock() {
                slot.get_or_insert(msg);
            }
        };
        let f = fault.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            record(&f, format!("显卡报错:{e}"));
        }));
        let f = fault.clone();
        device.set_device_lost_callback(move |reason, msg| {
            record(&f, format!("显卡设备丢失({reason:?}):{msg}"));
        });
        Self {
            device,
            queue,
            fault,
        }
    }

    /// 显卡运行中出过错就返回它
    fn health(&self) -> Result<(), Abort> {
        match self.fault.lock().ok().and_then(|slot| slot.clone()) {
            Some(msg) => Err(Abort::Failed(msg)),
            None => Ok(()),
        }
    }

    /// 在错误范围里建资源(着色器、管线等):编译失败、显存不够之类的错误在这里接住,
    /// 这一项跳过并写明原因
    fn scoped<T>(&self, what: &str, create: impl FnOnce() -> T) -> Result<T, Abort> {
        let scopes = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::OutOfMemory,
            wgpu::ErrorFilter::Internal,
        ]
        .map(|filter| self.device.push_error_scope(filter));
        let value = create();
        // 后进先出
        let mut error = None;
        for scope in scopes.into_iter().rev() {
            if let Some(e) = pollster::block_on(scope.pop()) {
                error.get_or_insert(e);
            }
        }
        if let Some(e) = error {
            return Err(Abort::failed(format!("{what}失败:{e}")));
        }
        self.health()?;
        Ok(value)
    }

    /// 等某次提交做完;None 表示等全部做完。超时或显卡出过错返回 Err
    fn wait(&self, index: Option<wgpu::SubmissionIndex>) -> Result<(), Abort> {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: index,
                timeout: Some(WAIT_TIMEOUT),
            })
            .map_err(|e| match e {
                wgpu::PollError::Timeout => Abort::failed(format!(
                    "显卡超过 {} 秒没做完一批活",
                    WAIT_TIMEOUT.as_secs()
                )),
                e => Abort::failed(format!("等待显卡完成出错:{e}")),
            })?;
        self.health()
    }

    /// 提交一批活并等它做完,返回用时
    fn time_batch(&self, submit: impl FnOnce() -> wgpu::SubmissionIndex) -> Result<f64, Abort> {
        let start = Instant::now();
        let index = submit();
        self.wait(Some(index))?;
        Ok(start.elapsed().as_secs_f64())
    }

    /// 连续往显卡上交活,直到截止时间或被取消。`batch()` 录一批活交上去,返回(提交号, 这批的工作量)。
    /// 最多 `depth` 批在途:交了新的一批才去等最早那批,显卡不会因为等处理器录命令而空转。
    /// 返回 总工作量 ÷ 用时(用时算到在途的全部做完)。
    fn pipelined(
        &self,
        duration: Duration,
        cancel: &CancelToken,
        depth: usize,
        mut batch: impl FnMut() -> (wgpu::SubmissionIndex, f64),
    ) -> Result<f64, Abort> {
        let start = Instant::now();
        let mut work = 0.0;
        let mut in_flight = VecDeque::new();
        while start.elapsed() < duration && !cancel.is_cancelled() {
            let (index, amount) = batch();
            work += amount;
            in_flight.push_back(index);
            while in_flight.len() >= depth {
                self.wait(in_flight.pop_front())?;
            }
        }
        self.wait(None)?;
        Ok(work / start.elapsed().as_secs_f64())
    }
}

// ---------------------------------------------------------------- 计算

/// 每个工作组的线程数
const WG_SIZE: u32 = 256;
/// 一次派发最多多少个工作组
const WG_COUNT: u32 = 4096;
/// 一批最多派发几次
const MAX_DISPATCHES: u32 = 64;
/// 每个线程的循环次数
const ITERS: u32 = 512;
/// 每次循环的浮点运算数:8 段 × 4 条链 × vec4 × FMA 算 2 次
const FLOPS_PER_ITER: u64 = 8 * 4 * 4 * 2;
/// 一个工作组的浮点运算量
const FLOPS_PER_GROUP: u64 = WG_SIZE as u64 * ITERS as u64 * FLOPS_PER_ITER;

// x 的四个分量都带上线程号(y/z/w 由 x 加常数得来,也都带上):只有 .x 跟着线程变的话,
// .yzw 在所有线程上都一样,新架构的编译器可能把它们当标量只算一份,测出来虚高
const COMPUTE_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let s = f32(id.x) * 1e-7;
    var x = vec4<f32>(s, s + 0.1, s + 0.2, s + 0.3);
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

/// 一批计算活:派发几次,每次多少个工作组
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ComputeBatch {
    groups: u32,
    dispatches: u32,
}

impl ComputeBatch {
    /// 按校准测出的速度(每秒做完多少个工作组)定每批的量,让一批约 [`BATCH_TARGET`]:
    /// 慢卡减少每次派发的工作组数,快卡一批多派发几次
    fn for_speed(groups_per_sec: f64) -> Self {
        let want = groups_per_sec * BATCH_TARGET.as_secs_f64();
        if want < f64::from(WG_COUNT) {
            return Self {
                groups: (want as u32).max(1),
                dispatches: 1,
            };
        }
        Self {
            groups: WG_COUNT,
            dispatches: ((want / f64::from(WG_COUNT)).round() as u32).clamp(1, MAX_DISPATCHES),
        }
    }

    fn flops(self) -> u64 {
        u64::from(self.groups) * u64::from(self.dispatches) * FLOPS_PER_GROUP
    }
}

impl Gpu {
    fn compute_setup(&self) -> Result<ComputeSetup, Abort> {
        self.scoped("建计算着色器", || {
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
        })
    }

    /// 录一批计算活交上去
    fn submit_compute(&self, setup: &ComputeSetup, batch: ComputeBatch) -> wgpu::SubmissionIndex {
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&setup.pipeline);
            pass.set_bind_group(0, &setup.bind_group, &[]);
            for _ in 0..batch.dispatches {
                pass.dispatch_workgroups(batch.groups, 1, 1);
            }
        }
        self.queue.submit([enc.finish()])
    }

    /// 测这块卡多快,定每批的量。从很小的派发起步,每次 ×4(先加工作组数,到顶了再加派发次数),
    /// 直到一次跑够 [`CALIBRATE_MIN`]。不直接拿满额派发计时:弱核显上一次满额派发就要一秒多,
    /// 这期间没法取消。
    fn compute_calibrate(
        &self,
        setup: &ComputeSetup,
        cancel: &CancelToken,
    ) -> Result<ComputeBatch, Abort> {
        let mut probe = ComputeBatch {
            groups: 16,
            dispatches: 1,
        };
        loop {
            cancel.check()?;
            let secs = self.time_batch(|| self.submit_compute(setup, probe))?;
            let groups = f64::from(probe.groups) * f64::from(probe.dispatches);
            if secs >= CALIBRATE_MIN.as_secs_f64() || probe.dispatches >= MAX_DISPATCHES {
                return Ok(ComputeBatch::for_speed(groups / secs.max(1e-6)));
            }
            if probe.groups < WG_COUNT {
                probe.groups = (probe.groups * 4).min(WG_COUNT);
            } else {
                probe.dispatches = (probe.dispatches * 4).min(MAX_DISPATCHES);
            }
        }
    }

    /// 结果是 总浮点运算量 ÷ 用时
    fn compute_gflops(
        &self,
        setup: &ComputeSetup,
        batch: ComputeBatch,
        duration: Duration,
        cancel: &CancelToken,
    ) -> Result<f64, Abort> {
        let flops = self.pipelined(duration, cancel, 2, || {
            (self.submit_compute(setup, batch), batch.flops() as f64)
        })?;
        Ok(flops / 1e9)
    }
}

// ---------------------------------------------------------------- 渲染

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
/// 方块数量:每边 GRID 个,铺成一个立方阵
const GRID: u32 = 64;
const INSTANCES: u32 = GRID * GRID * GRID;
/// 每批最多几帧(每帧单独提交)
const FRAMES_PER_SUBMIT: u32 = 4;
/// 一帧超过这么久就只留一批在途,取消最多等一帧做完
const SLOW_FRAME: Duration = Duration::from_millis(300);
/// 正面的绕序。相机坐标是 x 右、y 上、z 朝里(左手系),投影后朝着相机的面在屏幕上是顺时针的;
/// 用默认的逆时针会把朝相机的面剔掉,画的全是方块背面
const FRONT_FACE: wgpu::FrontFace = wgpu::FrontFace::Cw;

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
    fn render_setup(&self) -> Result<RenderSetup, Abort> {
        self.scoped("建渲染管线", || {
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
                    front_face: FRONT_FACE,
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
        })
    }

    /// 测一帧要多久,定每批几帧、几批在途。第一帧带着首次使用的开销,拿第二帧计时
    fn render_calibrate(&self, s: &RenderSetup, cancel: &CancelToken) -> Result<RenderPlan, Abort> {
        cancel.check()?;
        self.time_batch(|| self.submit_frame(s, 0))?;
        cancel.check()?;
        let secs = self.time_batch(|| self.submit_frame(s, 1))?;
        Ok(RenderPlan::for_frame_time(secs))
    }

    fn render_fps(
        &self,
        s: &RenderSetup,
        plan: RenderPlan,
        duration: Duration,
        cancel: &CancelToken,
    ) -> Result<f64, Abort> {
        let mut frame = 0u64;
        self.pipelined(duration, cancel, plan.depth, || {
            let mut index = self.submit_frame(s, frame);
            for _ in 1..plan.frames {
                frame += 1;
                index = self.submit_frame(s, frame);
            }
            frame += 1;
            (index, f64::from(plan.frames))
        })
    }

    /// 录一帧交上去。动画按帧号走,不按真实时间,保证每台机器画的是同一串画面
    fn submit_frame(&self, s: &RenderSetup, frame: u64) -> wgpu::SubmissionIndex {
        let t = frame as f32 / 60.0;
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
        self.queue.submit([enc.finish()])
    }
}

/// 渲染怎么交活:每批几帧、最多几批在途
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RenderPlan {
    frames: u32,
    depth: usize,
}

impl RenderPlan {
    /// 每批约 [`BATCH_TARGET`]、最多 [`FRAMES_PER_SUBMIT`] 帧;一帧就很久的卡每批 1 帧,
    /// 一帧超过 [`SLOW_FRAME`] 时只留一批在途
    fn for_frame_time(secs: f64) -> Self {
        let frames =
            ((BATCH_TARGET.as_secs_f64() / secs.max(1e-6)) as u32).clamp(1, FRAMES_PER_SUBMIT);
        let depth = if secs > SLOW_FRAME.as_secs_f64() {
            1
        } else {
            2
        };
        Self { frames, depth }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type V3 = [f32; 3];

    fn sub(a: V3, b: V3) -> V3 {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn dot(a: V3, b: V3) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn cross(a: V3, b: V3) -> V3 {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }
    fn normalize(a: V3) -> V3 {
        let l = dot(a, a).sqrt();
        [a[0] / l, a[1] / l, a[2] / l]
    }

    fn eye() -> V3 {
        [0.0, 20.0, -(GRID as f32) * 2.4]
    }

    /// 照着 RENDER_WGSL 里顶点着色器的相机和投影,把世界坐标算成 NDC(x 右、y 上)
    fn project(world: V3) -> [f32; 2] {
        let eye = eye();
        let fwd = normalize([-eye[0], -eye[1], -eye[2]]);
        let right = normalize(cross([0.0, 1.0, 0.0], fwd));
        let up = cross(fwd, right);
        let rel = sub(world, eye);
        let view = [dot(rel, right), dot(rel, up), dot(rel, fwd)];
        let f = 1.0 / (0.5f32 * 0.9).tan();
        let aspect = WIDTH as f32 / HEIGHT as f32;
        assert!(view[2] > 0.0, "点在相机后面");
        [view[0] * f / aspect / view[2], view[1] * f / view[2]]
    }

    /// 方块摆在场景里几个位置(旋转不改变绕序,不转也一样),逐个三角形看:朝着相机的必须按
    /// FRONT_FACE 算正面留下来,背着相机的必须被剔掉
    #[test]
    fn 朝相机的面不被剔除() {
        let verts = cube_vertices();
        let tri: Vec<&[f32]> = verts.chunks(18).collect();
        assert_eq!(tri.len(), 12);
        // 正中、偏右下、偏左上:六个面都轮到过朝相机
        for offset in [[0.0, 0.0, 0.0], [30.0, -40.0, 10.0], [-30.0, 40.0, 0.0]] {
            let mut kept = 0;
            for t in &tri {
                let p = |i: usize| {
                    let v = [t[i * 6], t[i * 6 + 1], t[i * 6 + 2]];
                    [v[0] + offset[0], v[1] + offset[1], v[2] + offset[2]]
                };
                let normal = [t[3], t[4], t[5]];
                let facing = dot(normal, sub(eye(), p(0))) > 0.0;
                let [a, b, c] = [p(0), p(1), p(2)].map(project);
                // NDC 里的有向面积,> 0 是逆时针
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                let front = match FRONT_FACE {
                    wgpu::FrontFace::Ccw => area > 0.0,
                    wgpu::FrontFace::Cw => area < 0.0,
                };
                assert_eq!(facing, front, "位置 {offset:?} 法线 {normal:?} 的面");
                kept += usize::from(front);
            }
            // 凸的方块从外面看,至少看得到两个面
            assert!(kept >= 4, "位置 {offset:?} 只留下 {kept} 个三角形");
        }
    }

    #[test]
    fn 计算每批的量() {
        // 慢卡:每秒 2000 个工作组,一批 50 毫秒 = 100 个,派发一次
        assert_eq!(
            ComputeBatch::for_speed(2000.0),
            ComputeBatch {
                groups: 100,
                dispatches: 1
            }
        );
        // 快卡:一批放满工作组再多派发几次
        assert_eq!(
            ComputeBatch::for_speed(f64::from(WG_COUNT) * 200.0),
            ComputeBatch {
                groups: WG_COUNT,
                dispatches: 10
            }
        );
        // 再快也有上限,再慢也至少一个工作组
        assert_eq!(ComputeBatch::for_speed(1e12).dispatches, MAX_DISPATCHES);
        assert_eq!(ComputeBatch::for_speed(0.1).groups, 1);
    }

    #[test]
    fn 渲染每批的帧数() {
        assert_eq!(
            RenderPlan::for_frame_time(0.002),
            RenderPlan {
                frames: FRAMES_PER_SUBMIT,
                depth: 2
            }
        );
        assert_eq!(RenderPlan::for_frame_time(0.02).frames, 2);
        assert_eq!(
            RenderPlan::for_frame_time(0.5),
            RenderPlan {
                frames: 1,
                depth: 1
            }
        );
    }
}
