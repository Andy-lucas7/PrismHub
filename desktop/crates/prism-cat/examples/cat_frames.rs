//! Renderiza quadros do gato fora da tela (GPU, sem janela) e salva PNGs para conferir com o
//! canvas de design: `cargo run -p prism-cat --example cat_frames -- <pasta>`.

use prism_cat::{draw_loading_grid, Cat, CatAssets, CatMode, CatPlacement, Tutorial};
use prism_engine::compositor::Compositor2D;
use prism_engine::gpu::GpuContext;

const W: u32 = 960;
const H: u32 = 540;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "cat-frames".into());
    std::fs::create_dir_all(&out)?;
    let gpu = GpuContext::new_headless().map_err(|e| format!("{e:?}"))?;
    let (device, queue) = (gpu.device(), gpu.queue());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut compositor = Compositor2D::new(device, queue, format);
    let mut canvas = compositor.create_canvas(device);
    let assets = CatAssets::new(&mut compositor, device, queue).ok_or("texturas recusadas")?;

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cat_frames"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cat_readback"),
        size: u64::from(W * H * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    // (nome, modo, segundos, pulo no meio)
    let shots: &[(&str, CatMode, f32)] = &[
        ("intro-1-fragmentos", CatMode::Intro, 2.2),
        ("intro-2-absorcao", CatMode::Intro, 3.4),
        ("intro-3-onda", CatMode::Intro, 3.75),
        ("intro-4-quique", CatMode::Intro, 5.62),
        ("intro-5-pousou", CatMode::Intro, 7.0),
        ("intro-6-piscadela", CatMode::Intro, 7.5),
        ("load-1", CatMode::Loading, 0.5),
        ("load-2-piscadela", CatMode::Loading, 1.73),
        ("load-3-olhando", CatMode::Loading, 2.2),
        ("guide-1-pulo", CatMode::Guide, 0.26),
        ("guide-2-olhando", CatMode::Guide, 1.2),
    ];
    for (name, mode, secs) in shots {
        let mut cat = Cat::new(*mode);
        let mut tut = Tutorial::new();
        let center = [W as f32 * 0.5, H as f32 * 0.45];
        let place = match mode {
            CatMode::Intro => CatPlacement::intro((W, H)),
            CatMode::Loading => CatPlacement::loading(center, H),
            CatMode::Guide => CatPlacement::guide(center, H),
        };
        if *mode == CatMode::Guide {
            tut.next(&mut cat);
            tut.aim(&mut cat, Some(place.to_units([60.0, 80.0])));
        }
        let mut t = 0.0;
        while t < *secs {
            cat.update(1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        canvas.begin(W, H);
        let title = assets.draw(&mut canvas, 10, place, &cat.pose());
        if *mode == CatMode::Loading {
            draw_loading_grid(
                &mut canvas,
                10,
                [center[0], center[1] + 0.21 * H as f32],
                56.0 * H as f32 / 1080.0 * 2.0,
                *secs,
                false,
            );
        }
        canvas.flush(&compositor, device, queue);
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        compositor.render(&mut encoder, &view, [0.0, 0.0, 0.0, 1.0], &canvas);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * 4),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::Maintain::Wait);
        let pixels = slice.get_mapped_range().to_vec();
        readback.unmap();
        let path = format!("{out}/{name}.png");
        image::save_buffer(&path, &pixels, W, H, image::ExtendedColorType::Rgba8)?;
        println!(
            "{path}{}",
            title
                .map(|t| format!("  (título a {:.0}%)", t.opacity * 100.0))
                .unwrap_or_default()
        );
    }
    assets.release(&mut compositor);
    Ok(())
}
