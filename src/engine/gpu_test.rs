use super::{animation::Pose, renderer::*};
use crate::models;
use eframe::wgpu::*;

#[tokio::test]
#[ignore = "Requires a GPU with push constants"]
async fn switch_models() {
    let adapter = Instance::default()
        .request_adapter(&Default::default())
        .await
        .unwrap();
    let (device, queue) = adapter
        .request_device(
            &DeviceDescriptor {
                required_features: Features::PUSH_CONSTANTS,
                required_limits: Limits {
                    max_push_constant_size: 256,
                    ..Limits::downlevel_defaults().using_resolution(adapter.limits())
                },
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    let folder = std::env::temp_dir().join(format!("avatar-test-{}", std::process::id()));
    let file = folder.join("settings.json");
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("character");
    std::fs::create_dir_all(&folder).unwrap();
    models::seed(&shipped, &file).unwrap();
    let dir = |id| models::folder(&file, id).unwrap();
    let mut gpu = AvatarGpuResources::new(&device, &queue, &dir("hoodie")).unwrap();
    let mut neutral = Vec::new();
    let mut original = Vec::new();
    let mut anim = super::animation::AnimationEngine::default();
    let mut settings = crate::config::defaults();
    let mut movie = std::env::var_os("POSE_RAW").map(|path| std::fs::File::create(path).unwrap());
    let frames = if movie.is_some() { 240 } else { 0 };
    let mut resting = Vec::new();
    let panda_movie = std::env::var_os("PANDA_PREVIEW").is_some();
    if panda_movie {
        settings["model"] = "panda".into();
    }
    let mut cfg = super::animation::AnimSettings::from_value(&settings);
    cfg.accepts_typing = !panda_movie;
    for frame in 0..11 + frames {
        let i = frame.min(11);
        let is_panda = (5..10).contains(&i) || (i == 11 && panda_movie);
        if i == 5 || (frame == 11 && panda_movie) {
            gpu.reload_model(&device, &queue, &dir("panda"))
                .unwrap();
        }
        if i == 1 || (frame == 11 && !panda_movie) {
            gpu.reload_model(&device, &queue, &dir("starlight"))
                .unwrap();
        }
        if i == 10 {
            gpu.reload_model(&device, &queue, &dir("hoodie")).unwrap();
        }
        let mut p = Pose::default();
        if i == 2 {
            p.head = 0.85;
            p.mouth = 0.86;
            p.hood = 0.75;
            p.nod = 0.3;
            p.arms = -1.;
            p.taps = [1., 0.];
        }
        if i == 3 {
            p.head = -0.8;
            p.blink = 1.;
            p.hood = -0.6;
        }
        if i == 6 {
            p.head = 1.;
            p.hood = 1.;
            p.eyes = 1.;
            p.mouth = 1.;
            p.arms = -1.;
            p.taps = [1., 0.];
        }
        if i == 7 {
            p.head = -1.;
            p.blink = 1.;
            p.nod = 1.;
            p.arms = 1.;
            p.taps = [0., 1.];
        }
        if i == 8 {
            p.eyes = -1.;
            p.wink = true;
            p.blink = 1.;
            p.mouth = 0.46;
        }
        if i == 9 {
            p.contact = 1.;
            p.mouth = 0.76;
        }
        if i == 11 {
            if frame == 96 {
                anim.trigger(super::animation::LiveAction::NodYes);
            }
            if frame == 152 {
                anim.set_expression(super::animation::Expression::Laugh);
            }
            if frame == 193 {
                anim.set_expression(super::animation::Expression::Neutral);
            }
            if frame == 80 && panda_movie {
                gpu.scene.trigger(3);
            }
            if frame == 50 && panda_movie {
                anim.trigger(super::animation::LiveAction::Wink);
            }
            p = anim.step(1. / 30., &cfg, false, 0.);
        }
        let r = gpu.scene.rig;
        let mut u = AvatarUniforms::from_state(p, &r, &[if i == 4 { 1. } else { 0. }; 19]);
        if i == 2 || i == 3 {
            for _ in 0..12 {
                gpu.scene.apply(&mut u, p, 1. / 60., true, true)
            }
        }
        if is_panda {
            for _ in 0..if i == 11 { 1 } else { 5 } {
                gpu.scene.apply(&mut u, p, 1. / 30., true, i == 11);
            }
        } else if i == 11 {
            gpu.scene.apply(&mut u, p, 1. / 30., true, true);
        }
        if std::env::var_os("BENCH_RIG").is_some() && [0, 1, 5].contains(&i) {
            for _ in 0..15 {
                gpu.render_and_publish(&device, &queue, &u);
            }
            device.poll(Maintain::Wait);
            let timer = std::time::Instant::now();
            for _ in 0..240 {
                gpu.render_and_publish(&device, &queue, &u);
            }
            device.poll(Maintain::Wait);
            println!(
                "batch {i}: {:.3} ms/frame",
                timer.elapsed().as_secs_f64() * 1000. / 240.
            );
        }
        gpu.render_and_publish(&device, &queue, &u);
        let rgba = super::offline::read_pixels(&gpu, &device, &queue).unwrap();
        assert_eq!(rgba[3], 0);
        assert!(rgba.chunks_exact(4).filter(|c| c[3] > 230).count() > 350000);
        if i == 5 {
            resting = rgba.clone()
        }
        if is_panda {
            let feet = OUTPUT_SIZE as usize * 4 * 920;
            assert!(rgba[feet..] == resting[feet..], "feet moved");
            if i != 5 && i != 11 {
                assert!(rgba != resting);
            }
        }
        if i == 11 {
            use std::io::Write;
            movie.as_mut().unwrap().write_all(&rgba).unwrap();
            continue;
        }
        if i == 0 {
            original = rgba.clone()
        }
        if i == 10 {
            assert!(original == rgba, "Hoodie changed after switching back")
        }
        if i == 1 {
            neutral = rgba.clone()
        }
        if i == 4 {
            assert!(neutral == rgba, "Lighting affected Starlight")
        }
        if let Some(dir) = std::env::var_os("POSE_DIR") {
            let mut out = png::Encoder::new(
                std::fs::File::create(std::path::PathBuf::from(dir).join(format!("pose{i}.png")))
                    .unwrap(),
                OUTPUT_SIZE,
                OUTPUT_SIZE,
            );
            out.set_color(png::ColorType::Rgba);
            out.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }

    // Ambient light must affect the colors without changing the silhouette.
    let mut red = [0.; 19];
    for i in 0..6 {
        red[i * 3] = 1.;
    }
    red[18] = 1.;
    let lit = AvatarUniforms::from_state(Pose::default(), &gpu.scene.rig, &red);
    gpu.render_and_publish(&device, &queue, &lit);
    let relit = super::offline::read_pixels(&gpu, &device, &queue).unwrap();
    assert!(relit != original);
    assert!(relit
        .iter()
        .skip(3)
        .step_by(4)
        .eq(original.iter().skip(3).step_by(4)));
    let test = dir("Overlay");
    std::fs::create_dir_all(&test).unwrap();
    let write = |name: &str, data: &[u8]| std::fs::write(test.join(name), data).unwrap();
    write("avatar.png", &std::fs::read(shipped.join("hoodie/avatar.png")).unwrap());
    write(
        "avatar.wgsl",
        include_bytes!("../../character/hoodie/avatar.wgsl"),
    );
    let mut m = serde_json::json!({"version":2,"name":"Overlay","neck":[627,853],
    "face":{"eyes":{"left":[498,646],"right":[759,646],"width":85},"mouth":{"at":[633,783],"width":67,"curve":17},"skin":"#ffd0ad"},"layers":[
      {"id":"base","shader":"avatar.wgsl","mask":"black.png","deformers":[{"input":"head","degrees":30}]},
      {"id":"prop","parent":"base","image":"avatar.png","scale":0.4,"clip":"black.png","z":3}
    ]});
    let mut black = vec![];
    png::Encoder::new(&mut black, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[0])
        .unwrap();
    write("black.png", &black);
    let load = |gpu: &mut AvatarGpuResources, m: &serde_json::Value| {
        write("character.json", &serde_json::to_vec(m).unwrap());
        gpu.reload_model(&device, &queue, &test)
    };
    let show = |gpu: &mut AvatarGpuResources| {
        let p = Pose::default();
        let mut u = AvatarUniforms::from_state(p, &gpu.scene.rig, &[0.; 19]);
        gpu.scene
            .apply(&mut u, Pose { head: 1., ..p }, 0.03, true, true);
        gpu.render_and_publish(&device, &queue, &u);
        super::offline::read_pixels(gpu, &device, &queue).unwrap()
    };
    load(&mut gpu, &m).unwrap();
    let masked = show(&mut gpu);
    assert!(
        masked == original,
        "masked transform or hidden layer changed base"
    );
    m["layers"][1]["clip"] = serde_json::Value::Null;
    load(&mut gpu, &m).unwrap();
    let composed = show(&mut gpu);
    assert!(composed != masked);
    write("avatar.wgsl", b"bad shader");
    assert!(load(&mut gpu, &m).is_err());
    assert!(show(&mut gpu) == composed);
    // Resize the same live target, including a model change and a return to 1x.
    // The full-size head and the screen-space floor both need the right scissor.
    assert!(gpu.set_output_scale(&device, 4).is_err());
    for model in ["mina-layered", "starlight-layered"] {
        gpu.reload_model(&device, &queue, &dir(model)).unwrap();
        let mut baseline = None;
        for scale in [1, 2, 3, 1] {
            gpu.set_output_scale(&device, scale).unwrap();
            let size = OUTPUT_SIZE * scale;
            let u = AvatarUniforms::from_state(Pose::default(), &gpu.scene.rig, &[0.; 19]);
            gpu.render_and_publish(&device, &queue, &u);
            let mut pixels = super::offline::read_pixels(&gpu, &device, &queue).unwrap();
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            let count = pixels.chunks_exact(4).filter(|p| p[3] > 127).count();
            let expected = *baseline.get_or_insert(count) * (scale * scale) as usize;
            assert!(count.abs_diff(expected) < expected / 100, "{model} at {scale}x");
            if scale == 2 {
                let path = folder.join("double.png");
                super::offline::write_png(&path, &mut pixels, size).unwrap();
                let reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()))
                    .read_info().unwrap();
                assert_eq!(reader.info().size(), (size, size));
            }
        }
    }
    std::fs::remove_dir_all(folder).unwrap();
}
