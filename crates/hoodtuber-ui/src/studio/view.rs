//! The package being looked at, and the questions the panes ask about it.
use anyhow::Result;
use eframe::egui::{self, Color32, ColorImage, TextureHandle};
use hoodtuber_engine::{
    image,
    package::{self, Layer, Manifest, Rate},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Overview,
    Layer(usize),
    Face,
    Node(usize),
    Action(usize),
    Control(usize),
    Output(usize),
    Pulse(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shown {
    Art,
    Mask,
    Clip,
    Rim,
}

pub(super) struct View {
    pub(super) dir: PathBuf,
    pub(super) m: Manifest,
    pub(super) selection: Selection,
    pub(super) shown: Shown,
    pub(super) show_pivot: bool,
    pub(super) show_bounds: bool,
    pub(super) filter: String,
    pub(super) collapsed_layers: HashSet<String>,
    pub(super) textures: Option<(usize, Shown, Textures)>,
    pub(super) texture_error: Option<String>,
    pub(super) children_map: HashMap<Option<String>, Vec<usize>>,
}

pub(super) struct Textures {
    pub(super) art: TextureHandle,
    pub(super) overlay: Option<TextureHandle>,
}

fn picture(dir: &Path, name: &str) -> Result<([usize; 2], Vec<u8>)> {
    let image = image::decode(&fs::read(package::asset(dir, name)?)?)?;
    Ok(([image.width as usize, image.height as usize], image.rgba))
}

impl Textures {
    fn load(ctx: &egui::Context, dir: &Path, l: &Layer, shown: Shown) -> Result<Self> {
        let (size, rgba) = picture(dir, &l.image)?;
        let art = ctx.load_texture(
            format!("studio-layer-{}", l.id),
            ColorImage::from_rgba_premultiplied(size, &rgba),
            Default::default(),
        );
        let overlay =
            match shown {
                Shown::Art => None,
                Shown::Mask => l
                    .mask
                    .as_ref()
                    .map(|file| load_overlay(ctx, dir, file, Color32::from_rgb(243, 68, 99), true)),
                Shown::Clip => l.clip.as_ref().map(|file| {
                    load_overlay(ctx, dir, file, Color32::from_rgb(96, 165, 250), true)
                }),
                Shown::Rim => l.rim.as_ref().map(|file| {
                    load_overlay(ctx, dir, file, Color32::from_rgb(154, 239, 206), false)
                }),
            }
            .transpose()?;
        Ok(Self { art, overlay })
    }
}

fn load_overlay(
    ctx: &egui::Context,
    dir: &Path,
    file: &str,
    tint: Color32,
    invert: bool,
) -> Result<TextureHandle> {
    let (size, rgba) = picture(dir, file)?;
    let pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| {
            let val = if invert { 255 - px[0] } else { px[3] };
            let alpha = (val as f32 * 0.55) as u8;
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha)
        })
        .collect();
    Ok(ctx.load_texture(
        format!("studio-overlay-{file}"),
        ColorImage { size, pixels },
        Default::default(),
    ))
}

fn build_children_map(layers: &[Layer]) -> HashMap<Option<String>, Vec<usize>> {
    let mut map: HashMap<Option<String>, Vec<usize>> = HashMap::new();
    for (i, l) in layers.iter().enumerate() {
        map.entry(l.parent.clone()).or_default().push(i);
    }
    map
}

fn expr_uses_token(expr: &str, token: &str) -> bool {
    expr.split_whitespace().any(|t| t == token)
}

fn rate_uses_token(rate: &Rate, token: &str) -> bool {
    matches!(rate, Rate::Formula(s) if expr_uses_token(s, token))
}

impl View {
    pub(super) fn load(dir: PathBuf) -> Result<Self> {
        let m = package::read(&dir)?;
        let children_map = build_children_map(&m.layers);
        let selection = if !m.layers.is_empty() {
            Selection::Layer(0)
        } else {
            Selection::Overview
        };
        Ok(Self {
            m,
            dir,
            selection,
            shown: Shown::Art,
            show_pivot: true,
            show_bounds: false,
            filter: String::new(),
            collapsed_layers: HashSet::new(),
            textures: None,
            texture_error: None,
            children_map,
        })
    }

    pub(super) fn resolve_signal(&self, token: &str) -> Option<(Selection, String)> {
        if let Some(id) = token.strip_prefix("ctl.") {
            if let Some(i) = self.m.controls.iter().position(|c| c.id == id) {
                return Some((Selection::Control(i), format!("ctl.{id}")));
            }
        }
        if let Some(i) = self.m.nodes.iter().position(|n| n.id == token) {
            return Some((Selection::Node(i), token.to_owned()));
        }
        if let Some(i) = self
            .m
            .actions
            .iter()
            .position(|a| a.signal.as_deref() == Some(token))
        {
            return Some((Selection::Action(i), self.m.actions[i].label.clone()));
        }
        if let Some(i) = self.m.pulses.iter().position(|p| p.id == token) {
            return Some((Selection::Pulse(i), format!("pulse:{token}")));
        }
        None
    }

    pub(super) fn usages_of(&self, token: &str) -> Vec<(Selection, String)> {
        let mut out = Vec::new();
        for (i, n) in self.m.nodes.iter().enumerate() {
            if expr_uses_token(&n.input, token)
                || n.paused
                    .as_deref()
                    .is_some_and(|p| expr_uses_token(p, token))
                || rate_uses_token(&n.hz, token)
                || n.damping
                    .as_ref()
                    .is_some_and(|d| rate_uses_token(d, token))
            {
                out.push((Selection::Node(i), format!("node · {}", n.id)));
            }
        }
        for (i, l) in self.m.layers.iter().enumerate() {
            let in_def = l.deformers.iter().any(|d| d.input == token);
            let in_sig = l.signals.iter().any(|s| s == token);
            if in_def || in_sig {
                out.push((Selection::Layer(i), format!("layer · {}", l.id)));
            }
        }
        for (i, o) in self.m.outputs.iter().enumerate() {
            if expr_uses_token(o, token) {
                out.push((Selection::Output(i), format!("output #{}", i + 1)));
            }
        }
        out
    }

    pub(super) fn matches_filter(&self, text: &str) -> bool {
        let q = self.filter.trim();
        q.is_empty() || text.to_lowercase().contains(&q.to_lowercase())
    }

    pub(super) fn ensure_layer_texture(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(l) = self.m.layers.get(idx) else {
            return;
        };
        if (self.shown == Shown::Mask && l.mask.is_none())
            || (self.shown == Shown::Clip && l.clip.is_none())
            || (self.shown == Shown::Rim && l.rim.is_none())
        {
            self.shown = Shown::Art;
        }
        let needs_load = self
            .textures
            .as_ref()
            .is_none_or(|(i, s, _)| *i != idx || *s != self.shown);
        if needs_load {
            match Textures::load(ctx, &self.dir, l, self.shown) {
                Ok(tex) => {
                    self.textures = Some((idx, self.shown, tex));
                    self.texture_error = None;
                }
                Err(e) => {
                    self.textures = None;
                    self.texture_error = Some(e.to_string());
                }
            }
        }
    }

    /// Takes over what was selected and shown before the files changed.
    pub(super) fn keep(&mut self, old: View) {
        self.selection = match old.selection {
            Selection::Layer(i) => {
                let id = old.m.layers.get(i).map(|l| &l.id);
                let same = self.m.layers.iter().position(|l| Some(&l.id) == id);
                same.map_or(Selection::Overview, Selection::Layer)
            }
            Selection::Node(i) => {
                let id = old.m.nodes.get(i).map(|n| &n.id);
                let same = self.m.nodes.iter().position(|n| Some(&n.id) == id);
                same.map_or(Selection::Overview, Selection::Node)
            }
            other => other,
        };
        self.shown = old.shown;
        self.show_pivot = old.show_pivot;
        self.show_bounds = old.show_bounds;
        self.filter = old.filter;
        self.collapsed_layers = old.collapsed_layers;
    }
}
