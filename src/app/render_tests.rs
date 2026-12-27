//! Checks the markdown view against the real text engine and fonts.
use super::*;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    painter: knave_renderer::WgpuPainter,
}

impl Gpu {
    fn new() -> Self {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let painter =
            knave_renderer::WgpuPainter::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb)
                .unwrap();
        Self {
            device,
            queue,
            painter,
        }
    }

    /// Paint one frame, saving it when `KNAVE_NOTEPAD_RENDER_DIR` is set.
    fn frame(&mut self, app: &mut Notes, [width, height]: [u32; 2], name: &str) {
        let size = [width as f32, height as f32];
        app.resize(size).unwrap();
        let mut list = app.view.scene.display_list(size, &mut self.painter).clone();
        app.paint_content(&mut list.commands, &mut self.painter);
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[wgpu::TextureFormat::Rgba8Unorm],
        });
        let view = texture.create_view(&Default::default());
        let text = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8Unorm),
            ..Default::default()
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.painter
            .encode_targets(
                &self.device,
                &self.queue,
                &mut encoder,
                &view,
                &text,
                (width, height),
                &list,
            )
            .unwrap();
        let pitch = (width * 4).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (pitch * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: Some(height),
                },
            },
            extent,
        );
        self.queue.submit([encoder.finish()]);
        let Some(dir) = std::env::var_os("KNAVE_NOTEPAD_RENDER_DIR") else {
            return;
        };
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, Result::unwrap);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        let pixels: Vec<u8> = mapped
            .chunks(pitch as usize)
            .flat_map(|row| &row[..width as usize * 4])
            .copied()
            .collect();
        let file = std::fs::File::create(Path::new(&dir).join(name)).unwrap();
        let mut png = png::Encoder::new(file, width, height);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
}

fn wait_for_colors(app: &mut Notes) {
    let start = Instant::now();
    while app.current().unwrap().colors.spans.is_empty() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{}",
            app.status()
        );
        app.receive_colors().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires a wgpu adapter and a network"]
fn real_fonts_draw_and_position_the_sample() {
    let mut gpu = Gpu::new();
    let (dir, mut app) = app();
    app.create().unwrap();
    app.insert_text(include_str!("sample.md")).unwrap();
    app.settings.word_wrap = true;
    // Downloads the Rust grammar.
    app.set_grammars(dir.path().join("grammars"));
    app.start_highlighter(|| {});
    let text = app.current().unwrap().doc.text.clone();
    let show = |app: &mut Notes, cursor: usize| {
        let doc = &mut app.current_mut().unwrap().doc;
        doc.place(cursor, false);
        (doc.scroll_row, doc.scroll_y) = (0, 0.0);
        app.view.live.stay();
    };

    show(&mut app, text.len());
    gpu.frame(&mut app, [1000, 1260], "rendered.png");
    wait_for_colors(&mut app);
    gpu.frame(&mut app, [1000, 1260], "colored.png");
    show(&mut app, text.find("bold").unwrap());
    gpu.frame(&mut app, [560, 900], "narrow.png");
    app.view.scene.set_theme(Theme::Light).unwrap();
    let from = text.find("italic").unwrap();
    show(&mut app, from);
    app.current_mut()
        .unwrap()
        .doc
        .place(text.find("Bread").unwrap(), true);
    gpu.frame(&mut app, [1000, 700], "selection.png");
    app.view.scene.set_theme(Theme::Dark).unwrap();
    app.on_action(Action::Toggled(ElementId(42), true)).unwrap();
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.settings.relative_numbers = true;
    show(&mut app, text.find("Partial").unwrap());
    gpu.frame(&mut app, [1000, 1260], "vim.png");
    app.settings.word_wrap = false;
    app.settings.show_whitespace = true;
    show(&mut app, text.find("println").unwrap());
    gpu.frame(&mut app, [760, 1100], "unwrapped.png");
    app.settings.word_wrap = true;

    let path = dir.path().join("example.rs");
    let code = "//! Example\nuse std::fs;\n\n#[derive(Debug)]\nstruct Point {\n    x: f32,\n}\n\nimpl Point {\n    /// Move it.\n    fn shift(&mut self, by: f32) -> bool {\n\t\tself.x += by * 2.0;\n        println!(\"moved {}\\n\", self.x);\n        self.x > LIMIT\n    }\n}\nconst LIMIT: f32 = 10.0;\n";
    std::fs::write(&path, code).unwrap();
    let note = app.view.active.clone().unwrap();
    app.open_file(&path).unwrap();
    gpu.frame(&mut app, [760, 560], "code-plain.png");
    wait_for_colors(&mut app);
    gpu.frame(&mut app, [760, 560], "code.png");
    app.view.scene.set_theme(Theme::Light).unwrap();
    gpu.frame(&mut app, [760, 560], "code-light.png");
    app.view.scene.set_theme(Theme::Dark).unwrap();
    app.open(note).unwrap();
    gpu.frame(&mut app, [1000, 1260], "back.png");

    // Clicking where the cursor is drawn puts it back in the same place.
    for (byte, _) in text.char_indices() {
        // Table bars are not drawn; clicking where one would be lands in a cell.
        let line = text[..byte].rfind('\n').map_or(0, |at| at + 1);
        if text[line..].starts_with('|') {
            continue;
        }
        app.current_mut().unwrap().doc.place(byte, false);
        app.view.live.follow();
        app.layout_markdown(&mut gpu.painter);
        let doc = &app.current().unwrap().doc;
        let caret = app.view.live.caret(doc).unwrap();
        let hit = app
            .view
            .live
            .hit(doc, [caret.x, caret.y + caret.height / 2.0]);
        app.current_mut().unwrap().doc.place(hit, false);
        let again = app.view.live.caret(&app.current().unwrap().doc).unwrap();
        assert!(
            (caret.x - again.x).abs() < 0.5 && caret.y == again.y,
            "byte {byte}: {caret:?} {again:?}"
        );
    }
}

#[test]
#[ignore = "requires a wgpu adapter; prints timings"]
fn typing_in_a_large_document_stays_fast() {
    let mut gpu = Gpu::new();
    let sample = include_str!("sample.md");
    let table = "| Name | Meaning |\n| --- | --- |\n".to_owned()
        + &"| **Done** | merged and verified on `master` |\n".repeat(2000);
    let documents = [10_000, 100_000, 1_000_000]
        .map(|size| sample.repeat(size / sample.len()))
        .into_iter()
        .chain([table]);
    for document in documents {
        let size = document.len();
        let (_dir, mut app) = app();
        app.create().unwrap();
        app.insert_text(&document).unwrap();
        let middle = app.current().unwrap().doc.lines() / 2;
        let start = app.current().unwrap().doc.start(middle);
        app.current_mut().unwrap().doc.place(start, false);
        app.view.live.follow();
        let opened = Instant::now();
        gpu.frame(&mut app, [1000, 1260], "large.png");
        let opened = opened.elapsed();
        let mut edit = Duration::ZERO;
        let mut layout = Duration::ZERO;
        for _ in 0..10 {
            let start = Instant::now();
            app.insert_text("x").unwrap();
            edit += start.elapsed();
            let start = Instant::now();
            app.layout_markdown(&mut gpu.painter);
            layout += start.elapsed();
        }
        println!(
            "{size} bytes: open {opened:?}, edit {:?}, layout {:?}",
            edit / 10,
            layout / 10
        );
    }
}
