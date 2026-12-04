//! The GPUs in this PC, and which one Clutch composites on.

/// PCI vendor ids of the GPU makers whose GPUs have hardware video encoders.
pub const NVIDIA: u32 = 0x10de;
pub const INTEL: u32 = 0x8086;
pub const AMD: u32 = 0x1002;

/// A GPU as the system lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub integrated: bool,
    /// A software rasterizer (WARP, llvmpipe), never picked on its own.
    pub software: bool,
    /// It drives the main display (Windows only; `false` when unknown).
    pub main_display: bool,
    /// The driver version, when the graphics API reports it.
    pub driver: String,
}

impl GpuInfo {
    pub(crate) fn from_wgpu(info: &wgpu::AdapterInfo) -> Self {
        Self {
            name: info.name.clone(),
            vendor: info.vendor,
            device: info.device,
            integrated: info.device_type == wgpu::DeviceType::IntegratedGpu,
            software: info.device_type == wgpu::DeviceType::Cpu,
            main_display: false,
            driver: info.driver.clone(),
        }
    }

    /// The hardware encoder family this GPU's maker ships ("nvenc", "qsv", "amf").
    pub fn encoder_family(&self) -> Option<&'static str> {
        if self.software {
            return None;
        }
        match self.vendor {
            NVIDIA => Some("nvenc"),
            INTEL => Some("qsv"),
            AMD => Some("amf"),
            _ => None,
        }
    }

    pub fn has_encoder(&self) -> bool {
        self.encoder_family().is_some()
    }
}

/// A GPU the user picked, remembered by name and PCI ids (not by its place in the list,
/// which changes when GPUs come and go).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterPick {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
}

impl AdapterPick {
    pub fn of(gpu: &GpuInfo) -> Self {
        Self {
            name: gpu.name.clone(),
            vendor: gpu.vendor,
            device: gpu.device,
        }
    }

    pub fn matches(&self, gpu: &GpuInfo) -> bool {
        self.vendor == gpu.vendor && self.device == gpu.device && self.name == gpu.name
    }
}

/// Why Automatic picked its GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoReason {
    /// The only GPU.
    Only,
    /// It drives the main display (and has an encoder): screen capture needs no copy
    /// between GPUs, and on a laptop the discrete GPU stays free for the game.
    MainDisplay,
    /// The main display's GPU has no hardware encoder and this one does.
    Encoder,
    /// The most powerful GPU (the main display's GPU isn't known).
    HighPerformance,
}

impl AutoReason {
    pub fn text(self) -> &'static str {
        match self {
            AutoReason::Only => "it's the only graphics card",
            AutoReason::MainDisplay => "it drives your main screen",
            AutoReason::Encoder => "it has a hardware encoder and your screen's card doesn't",
            AutoReason::HighPerformance => "it's the most powerful graphics card",
        }
    }
}

/// The GPU Automatic picks from `gpus` (software rasterizers only when nothing else is
/// there): the one driving the main display when it has a hardware encoder; otherwise a
/// GPU with an encoder, discrete first.
pub fn automatic(gpus: &[GpuInfo]) -> Option<(usize, AutoReason)> {
    let hardware: Vec<usize> = (0..gpus.len()).filter(|i| !gpus[*i].software).collect();
    match hardware.as_slice() {
        [] => return (!gpus.is_empty()).then_some((0, AutoReason::Only)),
        [only] => return Some((*only, AutoReason::Only)),
        _ => {}
    }
    let display = hardware.iter().copied().find(|i| gpus[*i].main_display);
    if let Some(d) = display
        && gpus[d].has_encoder()
    {
        return Some((d, AutoReason::MainDisplay));
    }
    // Discrete before integrated, encoder before none.
    let best = hardware.iter().copied().max_by_key(|i| {
        (
            gpus[*i].has_encoder(),
            !gpus[*i].integrated,
            usize::MAX - *i,
        )
    })?;
    let reason = if display.is_some() && gpus[best].has_encoder() {
        AutoReason::Encoder
    } else {
        AutoReason::HighPerformance
    };
    Some((best, reason))
}

/// The GPUs of the backend Clutch renders with (DX12 on Windows, Vulkan then GL on Linux).
pub fn list() -> Vec<GpuInfo> {
    list_with_adapters().into_iter().map(|(g, _)| g).collect()
}

/// [`list`], with the adapter of each GPU on `instance`'s backend.
pub(crate) fn list_on(instance: &wgpu::Instance) -> Vec<(GpuInfo, wgpu::Adapter)> {
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    let mut out: Vec<(GpuInfo, wgpu::Adapter)> = Vec::new();
    for adapter in adapters {
        let gpu = GpuInfo::from_wgpu(&adapter.get_info());
        // One entry per GPU (some drivers list a GPU twice).
        if !out.iter().any(|(g, _)| AdapterPick::of(g).matches(&gpu)) {
            out.push((gpu, adapter));
        }
    }
    mark_main_display(&mut out);
    out
}

fn list_with_adapters() -> Vec<(GpuInfo, wgpu::Adapter)> {
    for backends in crate::context::preferred_backends() {
        let instance = crate::context::instance(backends);
        let found = list_on(&instance);
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// Marks the GPU whose output holds the desktop's origin (the main display).
#[cfg(windows)]
fn mark_main_display(gpus: &mut [(GpuInfo, wgpu::Adapter)]) {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

    // SAFETY: plain DXGI enumeration; every interface is released when dropped.
    let found = unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return;
        };
        let mut found = None;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            let mut j = 0;
            while let Ok(output) = adapter.EnumOutputs(j) {
                j += 1;
                let Ok(o) = output.GetDesc() else { continue };
                let r = o.DesktopCoordinates;
                if o.AttachedToDesktop.as_bool() && r.left == 0 && r.top == 0 {
                    let len = desc.Description.iter().position(|c| *c == 0).unwrap_or(128);
                    let name = String::from_utf16_lossy(&desc.Description[..len]);
                    found = Some((desc.VendorId, desc.DeviceId, name));
                }
            }
            if found.is_some() {
                break;
            }
        }
        found
    };
    if let Some((vendor, device, name)) = found {
        for (g, _) in gpus.iter_mut() {
            g.main_display = g.vendor == vendor && g.device == device && g.name == name.trim();
        }
    }
}

#[cfg(not(windows))]
fn mark_main_display(_gpus: &mut [(GpuInfo, wgpu::Adapter)]) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, vendor: u32, integrated: bool, display: bool) -> GpuInfo {
        GpuInfo {
            name: name.into(),
            vendor,
            device: 1,
            integrated,
            software: false,
            main_display: display,
            ..Default::default()
        }
    }

    fn warp() -> GpuInfo {
        GpuInfo {
            name: "Microsoft Basic Render Driver".into(),
            vendor: 0x1414,
            software: true,
            ..Default::default()
        }
    }

    #[test]
    fn one_gpu_is_used() {
        let gpus = [gpu("NVIDIA", NVIDIA, false, true), warp()];
        assert_eq!(automatic(&gpus), Some((0, AutoReason::Only)));
        assert_eq!(automatic(&[warp()]), Some((0, AutoReason::Only)));
        assert_eq!(automatic(&[]), None);
    }

    #[test]
    fn hybrid_laptop_uses_the_screen_gpu() {
        // The panel is wired to the Intel GPU; the NVIDIA GPU has no outputs.
        let gpus = [
            gpu("NVIDIA GeForce GTX 1650 Ti", NVIDIA, false, false),
            gpu("Intel(R) UHD Graphics", INTEL, true, true),
        ];
        assert_eq!(automatic(&gpus), Some((1, AutoReason::MainDisplay)));
    }

    #[test]
    fn desktop_with_igpu_enabled_uses_the_screen_gpu() {
        let gpus = [
            gpu("Intel(R) UHD Graphics 770", INTEL, true, false),
            gpu("NVIDIA GeForce RTX 4070 Ti SUPER", NVIDIA, false, true),
        ];
        assert_eq!(automatic(&gpus), Some((1, AutoReason::MainDisplay)));
    }

    #[test]
    fn screen_gpu_without_encoder_gives_way() {
        let gpus = [
            gpu("Other display adapter", 0x1234, false, true),
            gpu("Intel(R) UHD Graphics", INTEL, true, false),
            gpu("AMD Radeon RX 6600", AMD, false, false),
        ];
        assert_eq!(automatic(&gpus), Some((2, AutoReason::Encoder)));
    }

    #[test]
    fn unknown_screen_gpu_prefers_discrete() {
        let gpus = [
            gpu("Intel(R) UHD Graphics", INTEL, true, false),
            gpu("NVIDIA GeForce RTX 3060", NVIDIA, false, false),
        ];
        assert_eq!(automatic(&gpus), Some((1, AutoReason::HighPerformance)));
    }

    #[test]
    fn picks_match_by_name_and_ids() {
        let a = gpu("Intel(R) UHD Graphics 770", INTEL, true, false);
        let pick = AdapterPick::of(&a);
        assert!(pick.matches(&a));
        assert!(!pick.matches(&GpuInfo {
            device: 2,
            ..a.clone()
        }));
        assert_eq!(a.encoder_family(), Some("qsv"));
        assert_eq!(warp().encoder_family(), None);
    }
}
