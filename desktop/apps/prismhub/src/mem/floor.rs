//! Quanto o Windows e o driver cobram antes de qualquer coisa nossa, passo a passo. A janela nunca
//! aparece: `PrismHub.exe --piso d3d11 | d3d12 | wgpu | wgpu-leve | nvml | nivra`.

use std::num::NonZeroIsize;

use windows::core::{w, IUnknown, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Direct3D12::*, Dxgi::Common::*, Dxgi::*};
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Memory::*, ProcessStatus::*, Threading::GetCurrentProcess};
use windows::Win32::UI::WindowsAndMessaging::*;

fn say(what: &str) {
    std::thread::sleep(std::time::Duration::from_millis(1200));
    unsafe {
        let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), m.cb);
        let (mut at, mut wc, mut image) = (0usize, 0u64, 0u64);
        let mut i = MEMORY_BASIC_INFORMATION::default();
        while VirtualQuery(Some(at as _), &mut i, std::mem::size_of_val(&i)) != 0 {
            if i.State == MEM_COMMIT {
                if i.Type == MEM_IMAGE { image += i.RegionSize as u64 } else if i.Protect.0 & PAGE_WRITECOMBINE.0 != 0 { wc += i.RegionSize as u64 }
            }
            match (i.BaseAddress as usize).checked_add(i.RegionSize) { Some(n) => at = n, None => break }
        }
        let mb = |n: u64| n as f64 / 1048576.0;
        let mut cards = String::new();
        if let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() {
            for n in 0.. {
                let Ok(a) = f.EnumAdapters1(n) else { break };
                let Ok(a3) = a.cast::<IDXGIAdapter3>() else { continue };
                let (mut l, mut s) = (DXGI_QUERY_VIDEO_MEMORY_INFO::default(), DXGI_QUERY_VIDEO_MEMORY_INFO::default());
                let _ = a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut l);
                let _ = a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut s);
                if l.CurrentUsage + s.CurrentUsage > 0 { cards += &format!("; adaptador {n}: placa {:.1}, compartilhada {:.1}", mb(l.CurrentUsage), mb(s.CurrentUsage)); }
            }
        }
        eprintln!("{what}: privada {:.1} MB, residente {:.1}, write-combine {:.1}, dlls {:.1}{cards}", mb(m.PrivateUsage as u64), mb(m.WorkingSetSize as u64), mb(wc), mb(image));
    }
}

fn window() -> Result<HWND> {
    unsafe {
        let h = GetModuleHandleW(None)?;
        unsafe extern "system" fn p(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p), hInstance: h.into(), lpszClassName: w!("piso"), ..Default::default() });
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("piso"), w!("piso"), WS_POPUP, 0, 0, 1920, 1080, None, None, h, None)
    }
}

fn swap(dev: &IUnknown, hwnd: HWND, n: u32) -> Result<IDXGISwapChain1> {
    unsafe {
        let f: IDXGIFactory2 = CreateDXGIFactory1()?;
        f.CreateSwapChainForHwnd(dev, hwnd, &DXGI_SWAP_CHAIN_DESC1 { Width: 1920, Height: 1080, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: n, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, ..Default::default() }, None, None)
    }
}

/// Cada etapa espera o driver assentar antes de ser lida.
pub fn run(mode: &str) -> Result<()> {
    eprintln!("== {mode}");
    say("processo vazio");
    let hwnd = window()?;
    say("janela");
    let low = || unsafe { CreateDXGIFactory1::<IDXGIFactory1>()?.EnumAdapters1(0) };
    match mode {
        "d3d11" => unsafe {
            let (mut d, mut c) = (None, None);
            D3D11CreateDevice(&low()?, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c))?;
            say("device D3D11");
            let d: ID3D11Device = d.unwrap();
            let s = swap(&d.cast()?, hwnd, 2)?;
            s.Present(0, DXGI_PRESENT(0)).ok()?;
            say("swapchain 1080p de 2");
        },
        "d3d12" => unsafe {
            let mut d: Option<ID3D12Device> = None;
            D3D12CreateDevice(&low()?, D3D_FEATURE_LEVEL_11_0, &mut d)?;
            let d = d.unwrap();
            say("device D3D12");
            let q: ID3D12CommandQueue = d.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?;
            say("fila");
            let s = swap(&q.cast()?, hwnd, 2)?;
            s.Present(0, DXGI_PRESENT(0)).ok()?;
            say("swapchain 1080p de 2");
            let h: ID3D12DescriptorHeap = d.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1_000_000, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 })?;
            say("+ tabela de 1 milhão de descritores (padrão da wgpu)");
            drop(h);
            say("sem ela");
        },
        "wgpu" | "wgpu-leve" => {
            let i = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::DX12, flags: wgpu::InstanceFlags::empty(), ..Default::default() });
            say("instância");
            let a = pollster::block_on(i.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, ..Default::default() })).expect("adaptador");
            eprintln!("   {}", a.get_info().name);
            say("adaptador");
            let mut limits = wgpu::Limits::default();
            if mode == "wgpu-leve" { limits.max_non_sampler_bindings = 32_768; }
            let (d, q) = pollster::block_on(a.request_device(&wgpu::DeviceDescriptor { required_limits: limits, memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default() }, None)).expect("device");
            say("device");
            q.submit([]);
            d.poll(wgpu::Maintain::Wait);
            say("device em uso");
        }
        "nvml" => {
            let mut p = crate::overlay::telemetry::Probe::new();
            say("contadores do Windows abertos");
            p.usage();
            say("+ uso lido");
            p.sample(crate::overlay::telemetry::Depth::Full);
            say("+ nvml");
            drop(p);
            say("tudo solto");
        }
        _ => {
            use raw_window_handle::*;
            let handles = nivra::gpu::NativeHandles { window: RawWindowHandle::Win32(Win32WindowHandle::new(NonZeroIsize::new(hwnd.0 as isize).unwrap())), display: RawDisplayHandle::Windows(WindowsDisplayHandle::new()) };
            let (gpu, mut s) = nivra::gpu::GpuContext::new(handles, 1920, 1080).expect("gpu");
            say("GpuContext");
            let mut r = nivra::Renderer::new(gpu, s.format());
            say("Renderer");
            r.warm();
            say("warm");
            r.begin((1920, 1080));
            r.finish();
            say("quadro vazio");
            r.release_memory();
            say("release_memory");
            let _ = &mut s;
        }
    }
    Ok(())
}
