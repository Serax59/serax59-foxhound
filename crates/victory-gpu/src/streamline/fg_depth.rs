//! The depth FSR 3 frame generation is given: that of what stands still in
//! the world, as it was a frame ago where that was farther.
//!
//! The generator tells what was covered in the frame before (its color there
//! is then left out) by the depths of the present frame alone, moved along
//! their motion: what is nearer now than the thing that covered it then counts
//! as never covered (`computeDisocclusionMask` of AMD's published frame
//! interpolation, SDK 2.4.0). The road behind a car the camera follows is: in
//! one frame at speed (2 m and more at 15 to 20 frames a second) it comes from
//! behind the car's rear to nearer than it, and the car's rear was painted on
//! it, half seen through, in each generated frame. With the depth such points
//! had a frame ago they are behind the car in both frames, and are found. A
//! point that is farther now keeps its depth: the other frame's test has the
//! same want. Both tests compare depths given here with depths given here, so
//! the ones that stand still may all be moved back alike.
//!
//! What stands still is known by its motion: that the camera's own movement
//! gives it, to a pixel and a tenth. The camera's is the title's own, the
//! matrices its velocity pass has ([`super::fg_camera`]); one that does not
//! fit the motion moves nothing.
//!
//! `VICTORY_FG_DEPTH_BEFORE=0`: the title's depth as it is (A/B-able).
//!
//! From Slaktarn700/SlaktarnVI (`framegen/depth.rs`, GPL-3.0-or-later), for
//! this tree's frame generation ([`super::fsr`]): recorded into the present's
//! list in front of the prepare dispatch.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use super::fg_camera::Reprojection;
use super::plan::{self, Camera};
use crate::host::{host, transition};

/// The camera moved this far in a frame (metres): it was cut.
const CUT: f32 = 50.0;

/// Whether the depth is given so (with FSR 3 frame generation).
pub(crate) fn on() -> bool {
    crate::toggled!("VICTORY_FG_DEPTH_BEFORE")
}

/// Whether the velocity pass's camera is to be recorded (`crate::draw`).
pub(crate) fn wanted() -> bool {
    on() && super::fsr::noting()
}

/// Presents with an upscaling since the last line: given the depth of a frame
/// ago, without the title's camera, left the title's depth for another reason.
static GIVEN: AtomicU32 = AtomicU32::new(0);
static NO_CAMERA: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);

const RS: &str = "RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t0, numDescriptors=2), UAV(u0)), UAV(u1)";

const SOURCE: &str = r#"
cbuffer Set : register(b0) {
    float4 rows[3];
    float2 plane;
    float2 motion_scale;
    uint2 size;
    uint2 unused;
};
Texture2D<float> depth : register(t0);
Texture2D<float2> motion : register(t1);
RWTexture2D<float> given : register(u0);
RWByteAddressBuffer counts : register(u1);
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    float d = depth.Load(int3(id.xy, 0));
    float result = d;
    float denominator = d - plane.x;
    float z = plane.y / denominator;
    bool stands = false, back = false;
    if (abs(denominator) > 1e-9 && z > 0 && z < 5000) {
        float2 uv = (id.xy + 0.5) / size;
        float4 at = float4(float2(uv.x * 2 - 1, 1 - uv.y * 2) * z, z, 1);
        float3 was = float3(dot(rows[0], at), dot(rows[1], at), dot(rows[2], at));
        if (was.z > 0.01) {
            float2 ndc = was.xy / was.z;
            float2 moved = (float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) - uv) * size;
            float2 told = motion.Load(int3(id.xy, 0)) * motion_scale;
            stands = length(moved - told) <= 1 + 0.1 * length(moved);
            back = stands && was.z > z;
            if (back) result = plane.x + plane.y / was.z;
        }
    }
    given[id.xy] = result;
    if (all((id.xy & 15) == 7)) {
        uint before;
        counts.InterlockedAdd(0, 1, before);
        if (stands) counts.InterlockedAdd(4, 1, before);
        if (back) counts.InterlockedAdd(8, 1, before);
    }
}
"#;

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    step: u32,
    counts: ID3D12Resource,
    counted: usize,
}
// SAFETY: D3D12 objects are free-threaded; the mapping lives as the buffer.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// Frames the views of one are left alone for (the presents in flight are
/// fewer).
const FRAMES: u32 = 16;

fn compiled() -> windows::core::Result<Vec<u8>> {
    crate::host::compile(&format!("#define RS \"{RS}\"\n{SOURCE}"), s!("main"), s!("cs_5_1"))
}

fn make(device: &ID3D12Device) -> windows::core::Result<Pass> {
    let code = compiled()?;
    let (counts, counted) = host().and_then(|h| h.shared_buffer(256)).ok_or_else(windows::core::Error::empty)?;
    // SAFETY: plain creations; the mapping holds the buffer; the root
    // signature is inside the shader (as in `crate::ambient`).
    unsafe {
        std::ptr::write_bytes(counted, 0, 256);
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        let pso = device.CreateComputePipelineState(&desc)?;
        let heap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: FRAMES * 3,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        })?;
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        Ok(Pass { root, pso, heap, step, counts, counted: counted as usize })
    }
}

static PASS: OnceLock<Option<Pass>> = OnceLock::new();

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    PASS.get_or_init(|| {
        make(device)
            .inspect_err(|e| tracing::warn!(error = %e, "FSR 3 frame generation: the title's depth is given as it is (no pass)"))
            .ok()
    })
    .as_ref()
}

/// For the frame-rate line (with `super::fsr::line_counts`): what the presents
/// since the last one were given, and of every 256th pixel of theirs how many
/// stand still and how many were moved back.
pub(super) fn line() {
    let [given, no_camera, left] = [&GIVEN, &NO_CAMERA, &LEFT].map(|c| c.swap(0, Relaxed));
    if given + no_camera + left == 0 {
        return;
    }
    static SEEN: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
    // SAFETY: the buffer's mapping, as long as the pass.
    let now = PASS.get().and_then(Option::as_ref).map_or([0; 3], |p| unsafe { (p.counted as *const [u32; 3]).read_volatile() });
    let [all, stands, back]: [u32; 3] = std::array::from_fn(|i| now[i].wrapping_sub(SEEN[i].swap(now[i], Relaxed)));
    tracing::info!(
        "FSR 3 frame generation's depth: {given} presents given that of a frame ago, {no_camera} without the title's camera, \
         {left} left the title's; of {all} points sampled {stands} stand still, {back} were moved back"
    );
}

/// View depth is `[1] / (device depth - [0])` (as the generator has it).
pub(super) fn planes(near: f32, far: f32, inverted: bool, infinite: bool) -> [f32; 2] {
    let (mut least, mut most) = (near.min(far), near.max(far));
    if inverted {
        (least, most) = (most, least);
    }
    let q = most / (least - most);
    match (inverted, infinite) {
        (_, false) => [-q, q * least],
        (false, true) => [1.0 + f32::EPSILON, -least - f32::EPSILON],
        (true, true) => [-f32::EPSILON, most],
    }
}

/// The pass's constants. `None` after a cut, or for inputs it does not read.
fn constants(before: &Reprojection, camera: &Camera, size: [u32; 2]) -> Option<[u32; 20]> {
    let fits = before.moved <= CUT && before.rows.as_flattened().iter().all(|v| v.is_finite());
    if !fits || camera.reset || camera.display_motion_vectors() || camera.render != size {
        return None;
    }
    let plane = planes(camera.near, camera.far, camera.depth_inverted(), camera.flags & plan::FFX_DEPTH_INFINITE != 0);
    let values = before.rows.into_iter().flatten().chain(plane).chain(camera.motion_scale);
    let mut words = [0; 20];
    for (word, value) in words.iter_mut().zip(values) {
        *word = value.to_bits();
    }
    words[16..18].copy_from_slice(&size);
    Some(words)
}

/// A depth texture's plane as a shader reads it.
fn depth_view(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => Some(DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS),
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_FLOAT => Some(DXGI_FORMAT_R32_FLOAT),
        _ => None,
    }
}

/// The depth given, for one swap chain.
#[derive(Default)]
pub(super) struct Before {
    texture: Option<(ID3D12Resource, [u32; 2])>,
    frames: u32,
}

impl Before {
    /// The depth to give for `inputs` in place of the title's, written by
    /// `list` in front of the prepare dispatch and left for a compute shader
    /// to read. `None`: the title's as it is.
    pub(super) fn record(&mut self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, inputs: &super::Inputs) -> Option<ID3D12Resource> {
        if !on() {
            return None;
        }
        // (Taken at every present with an upscaling: the cameras of the lists
        // submitted before it are this frame's.)
        let Some(before) = super::fg_camera::take_matching(inputs.camera.render, inputs.camera.jitter) else {
            NO_CAMERA.fetch_add(1, Relaxed);
            return None;
        };
        let given = self.dispatch(device, list, inputs, &before);
        if given.is_some() { &GIVEN } else { &LEFT }.fetch_add(1, Relaxed);
        given
    }

    fn dispatch(&mut self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, inputs: &super::Inputs, before: &Reprojection) -> Option<ID3D12Resource> {
        let (depth, motion) = (&inputs.depth.0, &inputs.motion.0);
        // shortcut: inputs a compute shader cannot read in the state they come in keep the title's depth
        // (both come in 0xc0 here); add barriers there and back if the line ever counts presents `left`.
        let readable = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 as u32;
        if inputs.depth.1 & readable == 0 || inputs.motion.1 & readable == 0 {
            return None;
        }
        // SAFETY: live textures.
        let [d, m] = [depth, motion].map(|t| unsafe { t.GetDesc() });
        let size = [d.Width as u32, d.Height];
        let view = depth_view(d.Format)?;
        if [m.Width as u32, m.Height] != size || m.Format != DXGI_FORMAT_R16G16_FLOAT {
            return None;
        }
        let words = constants(before, &inputs.camera, size)?;
        let pass = pass(device)?;
        let new = self.texture.as_ref().is_none_or(|(_, s)| *s != size);
        if new {
            if self.texture.is_some() {
                // (The lists that read the old one have run before it goes.)
                crate::host::settle_now(crate::host::WHY_SYNC);
            }
            self.texture = texture(device, size).map(|t| (t, size));
        }
        let (texture, _) = self.texture.as_ref()?;
        let at = self.frames % FRAMES * 3;
        self.frames = self.frames.wrapping_add(1);
        // SAFETY: an open list, closed and run before the next present's; live
        // resources (ours this holds on, the title's as the prepare dispatch
        // after this reads them); views no frame in flight reads; the heap
        // lives on.
        unsafe {
            let (cpu, gpu) = (pass.heap.GetCPUDescriptorHandleForHeapStart(), pass.heap.GetGPUDescriptorHandleForHeapStart());
            let slot = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + ((at + i) * pass.step) as usize };
            for (i, (resource, format)) in [(depth, view), (motion, DXGI_FORMAT_R16G16_FLOAT)].into_iter().enumerate() {
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                };
                device.CreateShaderResourceView(resource, Some(&desc), slot(i as u32));
            }
            device.CreateUnorderedAccessView(texture, None, None, slot(2));
            if !new {
                list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            }
            list.SetDescriptorHeaps(&[Some(pass.heap.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(&pass.pso);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + u64::from(at * pass.step) });
            list.SetComputeRootUnorderedAccessView(2, pass.counts.GetGPUVirtualAddress());
            list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        }
        Some(texture.clone())
    }
}

fn texture(device: &ID3D12Device, size: [u32; 2]) -> Option<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a card texture.
    let made = unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            crate::host::not_resident(),
            &desc,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            None,
            &mut texture,
        )
    }
    .and_then(|()| texture.as_ref().map_or(Ok(()), |t| crate::host::resident(device, t)));
    if let Err(e) = made {
        tracing::warn!(error = %e, ?size, "FSR 3 frame generation: no texture for the depth it is given");
        return None;
    }
    let texture = texture?;
    crate::host::name(&texture, || "frame generation's depth".to_owned());
    Some(texture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            jitter: [0.0; 2],
            motion_scale: [1.0; 2],
            render: [1484, 835],
            output: [2560, 1440],
            near: 10000.0,
            far: 0.15,
            fov_y: 0.558,
            reset: false,
            flags: plan::FFX_DEPTH_INVERTED,
        }
    }

    /// The title's planes (inverted depth, the far plane first) as its
    /// projection has them: view depth `0.15000226 / (depth + 1.5000226e-5)`.
    #[test]
    fn the_titles_planes() {
        let [a, b] = planes(10000.0, 0.15, true, false);
        assert!((a + 1.500_022_6e-5).abs() < 1e-9 && (b - 0.150_002_26).abs() < 1e-6, "{a} {b}");
        // The near plane is device depth 1, the far 0.
        assert!((b / (1.0 - a) - 0.15).abs() < 1e-4 && (b / (0.0 - a) - 10000.0).abs() < 1.0);
    }

    #[test]
    fn the_pass_compiles_with_its_root_signature() {
        assert!(!compiled().unwrap().is_empty());
    }

    #[test]
    fn constants_only_for_a_frame_the_pass_reads() {
        let before = Reprojection { rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 2.0]], moved: 2.0 };
        let words = constants(&before, &camera(), [1484, 835]).unwrap();
        assert_eq!(words[11], 2.0f32.to_bits());
        assert_eq!(words[14..18], [1.0f32.to_bits(), 1.0f32.to_bits(), 1484, 835]);
        assert!(constants(&before, &camera(), [1280, 720]).is_none(), "another size than the render's");
        assert!(constants(&before, &Camera { reset: true, ..camera() }, [1484, 835]).is_none(), "a reset");
        assert!(constants(&Reprojection { moved: 60.0, ..before }, &camera(), [1484, 835]).is_none(), "a cut");
        let display = Camera { flags: plan::FFX_DEPTH_INVERTED | plan::FFX_DISPLAY_RESOLUTION_MOTION_VECTORS, ..camera() };
        assert!(constants(&before, &display, [1484, 835]).is_none(), "motion vectors of the display's size");
    }
}
