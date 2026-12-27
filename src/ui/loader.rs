use super::*;
use crate::engine::{package, renderer::Scene};
use std::hash::{Hash, Hasher};
use std::path::Path;

/// Gives a fresh scene the slider values saved for this model.
pub fn apply_controls(scene: &mut Scene, id: &str, bridge: &RenderBridge) {
    let saved = bridge.controls.lock().unwrap();
    let m = scene.manifest.clone();
    for c in &m.controls {
        let value = saved[id][&c.id].as_f64().map_or(c.default, |v| v as f32);
        scene.graph.set_control(&m, &c.id, value);
    }
}

pub fn activate(scene: &mut Scene, id: &str, shared: &Shared, bridge: &RenderBridge) {
    apply_controls(scene, id, bridge);
    let m = &scene.manifest;
    *bridge.active.lock().unwrap() = Some((id.to_owned(), m.clone()));
    shared
        .capabilities
        .store(m.capabilities(), Ordering::Relaxed);
    shared.report(json!({"activeModel":id,"character":m.name,"renderError":""}));
}

fn stamp(dir: &Path) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut files = vec!["character.json".to_string(), "rig.json".to_string()];
    if let Ok(m) = package::read(dir) {
        for l in m.layers {
            files.push(l.image);
            files.push(l.shader);
            files.extend(l.mask);
            files.extend(l.clip);
            files.extend(l.rim);
        }
    }
    for name in files {
        if let Ok(path) = package::asset(dir, &name) {
            if let Ok(meta) = fs::metadata(path) {
                name.hash(&mut h);
                meta.len().hash(&mut h);
                meta.modified().ok().hash(&mut h);
            }
        }
    }
    h.finish()
}

// Decode and compile away from the render loop. The live scene stays valid
// until every layer in the replacement has been validated.
pub fn watch(
    device: wgpu::Device,
    queue: wgpu::Queue,
    res: &AvatarGpuResources,
    shared: Shared,
    bridge: Arc<RenderBridge>,
    id: String,
) -> mpsc::Receiver<(String, Scene)> {
    let (tx, rx) = mpsc::sync_channel(1);
    let layout = res.bind_group_layout.clone();
    let sampler = res.sampler.clone();
    let mut previous = models::folder(&shared.file, &id)
        .ok()
        .map(|dir| (id, stamp(&dir)));
    thread::spawn(move || {
        while !bridge.shutdown.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(300));
            let id = shared.settings.lock().unwrap()["model"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let Ok(dir) = models::folder(&shared.file, &id) else {
                continue;
            };
            let key = (id.clone(), stamp(&dir));
            if previous.as_ref() == Some(&key) {
                continue;
            }
            previous = Some(key);
            let result = Scene::load(&device, &queue, &dir, &layout, &sampler);
            if shared.settings.lock().unwrap()["model"] != id
                || previous.as_ref().unwrap().1 != stamp(&dir)
            {
                previous = None;
                continue;
            }
            match result {
                Ok(scene) => {
                    if tx.send((id, scene)).is_err() {
                        break;
                    }
                }
                Err(e) => shared.report(json!({"renderError":format!("{id} · {e:#}")})),
            }
        }
    });
    rx
}
