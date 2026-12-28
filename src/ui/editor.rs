//! Studio: a read-only model inspector inspired by Live2D / rigging editors.
//! Shows the full layer hierarchy tree, physics springs, actions, controls,
//! shader outputs, pulses, and their cross-dependencies. Packages are authored
//! in their files; nothing here writes to them.
use super::*;
use crate::engine::{
    package::{self, Layer, NodeKind, Rate},
    renderer::decode_avatar_png,
};
use anyhow::Result;
use egui::{ColorImage, Pos2, Rect, Sense, TextureHandle, Vec2};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Editor {
    view: Option<View>,
    /// Package folder and content stamp last read, also when reading it failed.
    seen: Option<(PathBuf, u64)>,
    checked: Option<Instant>,
    notice: String,
    /// Set when the shown model differs from its shipped original.
    modified: Option<PathBuf>,
    confirm_reset: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Selection {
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
enum Shown {
    Art,
    Mask,
    Clip,
    Rim,
}

#[derive(Clone, Copy)]
enum NodeIcon {
    Diamond,
    Folder,
    Layer,
    Dot,
    Ring,
    Play,
    Toggle,
    Slider,
    Wave,
}

struct View {
    dir: PathBuf,
    m: Manifest,
    selection: Selection,
    shown: Shown,
    show_pivot: bool,
    show_bounds: bool,
    filter: String,
    collapsed_layers: HashSet<String>,
    textures: Option<(usize, Shown, Textures)>,
    texture_error: Option<String>,
    children_map: HashMap<Option<String>, Vec<usize>>,
}

struct Textures {
    art: TextureHandle,
    overlay: Option<TextureHandle>,
}

fn image(dir: &Path, name: &str) -> Result<([usize; 2], Vec<u8>)> {
    let (w, h, rgba, _) = decode_avatar_png(&fs::read(package::asset(dir, name)?)?)?;
    Ok(([w as usize, h as usize], rgba))
}

impl Textures {
    fn load(ctx: &egui::Context, dir: &Path, l: &Layer, shown: Shown) -> Result<Self> {
        let (size, rgba) = image(dir, &l.image)?;
        let art = ctx.load_texture(
            format!("studio-layer-{}", l.id),
            ColorImage::from_rgba_premultiplied(size, &rgba),
            Default::default(),
        );
        let overlay = match shown {
            Shown::Art => None,
            Shown::Mask => l
                .mask
                .as_ref()
                .map(|file| load_overlay(ctx, dir, file, Color32::from_rgb(243, 68, 99), true)),
            Shown::Clip => l
                .clip
                .as_ref()
                .map(|file| load_overlay(ctx, dir, file, Color32::from_rgb(96, 165, 250), true)),
            Shown::Rim => l
                .rim
                .as_ref()
                .map(|file| load_overlay(ctx, dir, file, Color32::from_rgb(154, 239, 206), false)),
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
    let (size, rgba) = image(dir, file)?;
    let pixels = rgba
        .chunks_exact(4)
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

fn kind_label(kind: NodeKind) -> (&'static str, BadgeTone) {
    match kind {
        NodeKind::Spring => ("Spring", BadgeTone::Accent),
        NodeKind::Trail => ("Trail", BadgeTone::Amber),
        NodeKind::Pendulum => ("Pendulum", BadgeTone::Success),
    }
}

fn parse_hex_color(s: &str) -> Option<Color32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

impl View {
    fn load(dir: PathBuf) -> Result<Self> {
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

    fn resolve_signal(&self, token: &str) -> Option<(Selection, String)> {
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

    fn usages_of(&self, token: &str) -> Vec<(Selection, String)> {
        let mut out = Vec::new();
        for (i, n) in self.m.nodes.iter().enumerate() {
            if expr_uses_token(&n.input, token)
                || n.paused.as_deref().is_some_and(|p| expr_uses_token(p, token))
                || rate_uses_token(&n.hz, token)
                || n.damping.as_ref().is_some_and(|d| rate_uses_token(d, token))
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

    fn matches_filter(&self, text: &str) -> bool {
        let q = self.filter.trim();
        q.is_empty() || text.to_lowercase().contains(&q.to_lowercase())
    }

    fn ensure_layer_texture(&mut self, ctx: &egui::Context, idx: usize) {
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

    fn draw_tree_pane(&mut self, ui: &mut egui::Ui, reserved_bottom: f32) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Model Tree")
                    .size(13.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::badge(ui, BadgeTone::Neutral, "Read-only", false);
            });
        });
        ui.add_space(6.0);

        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter layers, springs, signals…")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);

        let scroll_h = (ui.available_height() - reserved_bottom).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("studio_tree_scroll")
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;

                let selected_root = self.selection == Selection::Overview;
                if tree_row(
                    ui,
                    0,
                    NodeIcon::Diamond,
                    theme::ACCENT_TEXT,
                    &self.m.name,
                    Some(&format!("{} layers", self.m.layers.len())),
                    selected_root,
                    None,
                )
                .clicked()
                {
                    self.selection = Selection::Overview;
                }

                ui.add_space(4.0);

                // Layers hierarchy tree
                let filtering = !self.filter.trim().is_empty();
                tree_group(
                    ui,
                    "studio_grp_layers",
                    &format!("Layers ({})", self.m.layers.len()),
                    true,
                    |ui| {
                        let roots = self
                            .children_map
                            .get(&None)
                            .cloned()
                            .unwrap_or_default();
                        for root_idx in roots {
                            self.draw_layer_node(ui, root_idx, 0, filtering);
                        }
                    },
                );

                // Face & neck
                if self.matches_filter("face")
                    || self.matches_filter("neck")
                    || self.matches_filter("eyes")
                    || self.matches_filter("mouth")
                {
                    ui.add_space(4.0);
                    let meta = if self.m.face.is_some() {
                        "active"
                    } else {
                        "none"
                    };
                    if tree_row(
                        ui,
                        0,
                        NodeIcon::Ring,
                        theme::TEXT_SECONDARY,
                        "Face & Neck",
                        Some(meta),
                        self.selection == Selection::Face,
                        None,
                    )
                    .clicked()
                    {
                        self.selection = Selection::Face;
                    }
                }

                // Springs & Physics
                if !self.m.nodes.is_empty() {
                    let matching: Vec<usize> = self
                        .m
                        .nodes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| {
                            self.matches_filter(&n.id) || self.matches_filter(&n.input)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if !matching.is_empty() {
                        ui.add_space(4.0);
                        tree_group(
                            ui,
                            "studio_grp_nodes",
                            &format!("Springs & Physics ({})", matching.len()),
                            false,
                            |ui| {
                                for i in matching {
                                    let n = &self.m.nodes[i];
                                    let color = match n.kind {
                                        NodeKind::Spring => theme::ACCENT_TEXT,
                                        NodeKind::Trail => theme::AMBER_TEXT,
                                        NodeKind::Pendulum => theme::SUCCESS,
                                    };
                                    let hz_text = format!("{} Hz", n.hz);
                                    if tree_row(
                                        ui,
                                        0,
                                        NodeIcon::Dot,
                                        color,
                                        &n.id,
                                        Some(&hz_text),
                                        self.selection == Selection::Node(i),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.selection = Selection::Node(i);
                                    }
                                }
                            },
                        );
                    }
                }

                // Actions
                if !self.m.actions.is_empty() {
                    let matching: Vec<usize> = self
                        .m
                        .actions
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| {
                            self.matches_filter(&a.label)
                                || a.signal.as_deref().is_some_and(|s| self.matches_filter(s))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if !matching.is_empty() {
                        ui.add_space(4.0);
                        tree_group(
                            ui,
                            "studio_grp_actions",
                            &format!("Actions ({})", matching.len()),
                            false,
                            |ui| {
                                for i in matching {
                                    let a = &self.m.actions[i];
                                    let kind = if a.toggle {
                                        "switch"
                                    } else if a.signal.is_some() {
                                        "shot"
                                    } else {
                                        "built-in"
                                    };
                                    if tree_row(
                                        ui,
                                        0,
                                        if a.toggle {
                                            NodeIcon::Toggle
                                        } else {
                                            NodeIcon::Play
                                        },
                                        theme::TEXT_SECONDARY,
                                        &a.label,
                                        Some(kind),
                                        self.selection == Selection::Action(i),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.selection = Selection::Action(i);
                                    }
                                }
                            },
                        );
                    }
                }

                // Controls
                if !self.m.controls.is_empty() {
                    let matching: Vec<usize> = self
                        .m
                        .controls
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| {
                            self.matches_filter(&c.id) || self.matches_filter(&c.label)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if !matching.is_empty() {
                        ui.add_space(4.0);
                        tree_group(
                            ui,
                            "studio_grp_controls",
                            &format!("Controls ({})", matching.len()),
                            false,
                            |ui| {
                                for i in matching {
                                    let c = &self.m.controls[i];
                                    let meta = format!("ctl.{}", c.id);
                                    if tree_row(
                                        ui,
                                        0,
                                        NodeIcon::Slider,
                                        theme::TEXT_SECONDARY,
                                        &c.label,
                                        Some(&meta),
                                        self.selection == Selection::Control(i),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.selection = Selection::Control(i);
                                    }
                                }
                            },
                        );
                    }
                }

                // Outputs & Pulses
                if !self.m.outputs.is_empty() || !self.m.pulses.is_empty() {
                    let out_match: Vec<usize> = self
                        .m
                        .outputs
                        .iter()
                        .enumerate()
                        .filter(|(i, o)| {
                            self.matches_filter(&format!("output {}", i + 1))
                                || self.matches_filter(o)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    let pulse_match: Vec<usize> = self
                        .m
                        .pulses
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| self.matches_filter(&p.id))
                        .map(|(i, _)| i)
                        .collect();
                    if !out_match.is_empty() || !pulse_match.is_empty() {
                        ui.add_space(4.0);
                        tree_group(
                            ui,
                            "studio_grp_outputs",
                            &format!(
                                "Outputs & Pulses ({})",
                                out_match.len() + pulse_match.len()
                            ),
                            false,
                            |ui| {
                                for i in out_match {
                                    if tree_row(
                                        ui,
                                        0,
                                        NodeIcon::Play,
                                        theme::TEXT_MUTED,
                                        &format!("Output #{}", i + 1),
                                        None,
                                        self.selection == Selection::Output(i),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.selection = Selection::Output(i);
                                    }
                                }
                                for i in pulse_match {
                                    let p = &self.m.pulses[i];
                                    if tree_row(
                                        ui,
                                        0,
                                        NodeIcon::Wave,
                                        theme::AMBER_TEXT,
                                        &p.id,
                                        Some(&format!("{}s", p.interval)),
                                        self.selection == Selection::Pulse(i),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.selection = Selection::Pulse(i);
                                    }
                                }
                            },
                        );
                    }
                }
            });
    }

    fn subtree_matches(&self, idx: usize) -> bool {
        let l = &self.m.layers[idx];
        if self.matches_filter(&l.id)
            || self.matches_filter(&l.image)
            || self.matches_filter(&l.shader)
            || l.signals.iter().any(|s| self.matches_filter(s))
            || l.deformers.iter().any(|d| self.matches_filter(&d.input))
        {
            return true;
        }
        self.children_map
            .get(&Some(l.id.clone()))
            .is_some_and(|children| children.iter().any(|&c| self.subtree_matches(c)))
    }

    fn draw_layer_node(&mut self, ui: &mut egui::Ui, idx: usize, depth: usize, filtering: bool) {
        if filtering && !self.subtree_matches(idx) {
            return;
        }
        let l_id = self.m.layers[idx].id.clone();
        let z = self.m.layers[idx].z;
        let has_mask = self.m.layers[idx].mask.is_some();
        let has_clip = self.m.layers[idx].clip.is_some();
        let children = self
            .children_map
            .get(&Some(l_id.clone()))
            .cloned()
            .unwrap_or_default();
        let has_children = !children.is_empty();
        let is_collapsed = !filtering && self.collapsed_layers.contains(&l_id);
        let expand_state = has_children.then_some(!is_collapsed);

        let mut meta = format!("z{z}");
        if has_mask {
            meta.push_str(" M");
        }
        if has_clip {
            meta.push_str(" C");
        }
        let selected = self.selection == Selection::Layer(idx);
        let icon = if has_children {
            NodeIcon::Folder
        } else {
            NodeIcon::Layer
        };
        let resp = tree_row(
            ui,
            depth,
            icon,
            if selected {
                theme::ACCENT_TEXT
            } else {
                theme::TEXT_SECONDARY
            },
            &l_id,
            Some(&meta),
            selected,
            expand_state,
        );
        if resp.clicked() {
            let chevron_right = resp.rect.left() + 6.0 + depth as f32 * 14.0 + 16.0;
            let on_chevron = has_children
                && ui
                    .ctx()
                    .pointer_latest_pos()
                    .is_some_and(|p| p.x < chevron_right);
            if on_chevron {
                if is_collapsed {
                    self.collapsed_layers.remove(&l_id);
                } else {
                    self.collapsed_layers.insert(l_id.clone());
                }
            } else {
                self.selection = Selection::Layer(idx);
            }
        }
        if has_children && !is_collapsed {
            for child_idx in children {
                self.draw_layer_node(ui, child_idx, depth + 1, filtering);
            }
        }
    }

    fn draw_viewport(&mut self, ui: &mut egui::Ui, preview_tex: Option<egui::TextureId>) {
        match self.selection.clone() {
            Selection::Layer(idx) => {
                if idx >= self.m.layers.len() {
                    return;
                }
                self.ensure_layer_texture(ui.ctx(), idx);
                let l = &self.m.layers[idx];

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&l.id)
                            .size(14.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    widgets::badge(ui, BadgeTone::Neutral, &format!("z {}", l.z), false);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut bounds = self.show_bounds;
                        if ui.toggle_value(&mut bounds, "Bounds").changed() {
                            self.show_bounds = bounds;
                        }
                        let mut pivot = self.show_pivot;
                        if ui.toggle_value(&mut pivot, "Pivot").changed() {
                            self.show_pivot = pivot;
                        }
                        ui.separator();
                        let mut modes = vec![(Shown::Art, "Art")];
                        if l.mask.is_some() {
                            modes.push((Shown::Mask, "Mask"));
                        }
                        if l.clip.is_some() {
                            modes.push((Shown::Clip, "Clip"));
                        }
                        if l.rim.is_some() {
                            modes.push((Shown::Rim, "Rim"));
                        }
                        widgets::segmented_control(ui, &mut self.shown, &modes);
                    });
                });
                ui.add_space(8.0);

                let avail = ui.available_size();
                let side = avail.x.min((avail.y - 26.0).max(160.0)).max(160.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x, side), Sense::hover());
                let canvas = Rect::from_center_size(rect.center(), Vec2::splat(side));
                draw_checkerboard(ui.painter(), canvas, 14.0);
                ui.painter().rect_stroke(
                    canvas,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, theme::CARD_BORDER),
                    egui::StrokeKind::Inside,
                );

                if let Some((_, _, tex)) = &self.textures {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    ui.painter().image(tex.art.id(), canvas, uv, Color32::WHITE);
                    if let Some(ov) = &tex.overlay {
                        ui.painter().image(ov.id(), canvas, uv, Color32::WHITE);
                    }
                } else if let Some(err) = &self.texture_error {
                    ui.painter().text(
                        canvas.center(),
                        egui::Align2::CENTER_CENTER,
                        err,
                        egui::FontId::proportional(12.0),
                        Color32::LIGHT_RED,
                    );
                }

                if self.show_bounds {
                    if let Some([x0, y0, x1, y1]) = l.bounds {
                        let b = Rect::from_min_max(
                            canvas.min + Vec2::new(x0, y0) * side,
                            canvas.min + Vec2::new(x1, y1) * side,
                        );
                        ui.painter().rect_stroke(
                            b,
                            0.0,
                            Stroke::new(1.5_f32, theme::AMBER),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                if self.show_pivot {
                    let c = canvas.min + Vec2::new(l.pivot[0], l.pivot[1]) * side;
                    let p = ui.painter();
                    let arm = 10.0;
                    p.line_segment(
                        [Pos2::new(c.x - arm, c.y), Pos2::new(c.x + arm, c.y)],
                        Stroke::new(1.5_f32, Color32::BLACK),
                    );
                    p.line_segment(
                        [Pos2::new(c.x, c.y - arm), Pos2::new(c.x, c.y + arm)],
                        Stroke::new(1.5_f32, Color32::BLACK),
                    );
                    p.circle_filled(c, 5.5, Color32::BLACK);
                    p.circle_filled(c, 3.5, Color32::from_rgb(154, 239, 206));
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{}  ·  {}  ·  pivot ({:.3}, {:.3})",
                        l.image, l.shader, l.pivot[0], l.pivot[1]
                    ))
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.m.name)
                            .size(14.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    widgets::badge(ui, BadgeTone::Accent, "Live preview", true);
                });
                ui.add_space(8.0);
                let avail = ui.available_size();
                let side = avail.x.min((avail.y - 16.0).max(180.0)).max(180.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x, side), Sense::hover());
                let canvas = Rect::from_center_size(rect.center(), Vec2::splat(side));
                ui.painter().rect(
                    canvas,
                    CornerRadius::same(12),
                    theme::SIDEBAR_BG,
                    Stroke::new(1.0_f32, theme::CARD_BORDER),
                    egui::StrokeKind::Inside,
                );
                if let Some(tex_id) = preview_tex {
                    ui.painter().image(
                        tex_id,
                        canvas.shrink(4.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        canvas.center(),
                        egui::Align2::CENTER_CENTER,
                        "Select a layer on the left to inspect its artwork and masks",
                        egui::FontId::proportional(12.5),
                        theme::TEXT_MUTED,
                    );
                }
            }
        }
    }

    fn draw_inspector_pane(&mut self, ui: &mut egui::Ui) {
        let mut jump: Option<Selection> = None;

        egui::ScrollArea::vertical()
            .id_salt("studio_inspector_scroll")
            .show(ui, |ui| match self.selection.clone() {
                Selection::Overview => {
                    widgets::pane_header(
                        ui,
                        &self.m.name,
                        if self.m.description.is_empty() {
                            Some("Model package overview")
                        } else {
                            Some(&self.m.description)
                        },
                    );
                    widgets::section_card(ui, Some("SUMMARY"), |ui| {
                        kv_row(ui, "Manifest version", &self.m.version.to_string());
                        kv_row(ui, "Layers", &self.m.layers.len().to_string());
                        kv_row(ui, "Springs / Nodes", &self.m.nodes.len().to_string());
                        kv_row(ui, "Actions", &self.m.actions.len().to_string());
                        kv_row(ui, "Controls", &self.m.controls.len().to_string());
                        kv_row(ui, "Expressions", &self.m.expressions.len().to_string());
                        kv_row(ui, "Shader outputs", &self.m.outputs.len().to_string());
                        kv_row(ui, "Pulses", &self.m.pulses.len().to_string());
                        widgets::divider(ui);
                        kv_row(
                            ui,
                            "Keyboard input",
                            if self.m.keyboard { "Yes" } else { "No" },
                        );
                        kv_row(
                            ui,
                            "Ambient light",
                            if self.m.ambient { "Yes" } else { "No" },
                        );
                    });
                    if !self.m.expressions.is_empty() {
                        widgets::section_card(ui, Some("EXPRESSIONS"), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for e in &self.m.expressions {
                                    widgets::badge(ui, BadgeTone::Neutral, e.label(), false);
                                }
                            });
                        });
                    }
                }
                Selection::Layer(idx) => {
                    let Some(l) = self.m.layers.get(idx).cloned() else {
                        return;
                    };
                    widgets::pane_header(ui, &l.id, Some(&format!("Layer · z-depth {}", l.z)));

                    widgets::section_card(ui, Some("HIERARCHY & ASSETS"), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Parent")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match &l.parent {
                                    Some(pid) => {
                                        let target =
                                            self.m.layers.iter().position(|x| x.id == *pid);
                                        if dep_chip(ui, pid, BadgeTone::Accent).clicked() {
                                            if let Some(pidx) = target {
                                                jump = Some(Selection::Layer(pidx));
                                            }
                                        }
                                    }
                                    None => {
                                        ui.label(
                                            RichText::new("root")
                                                .size(12.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    }
                                },
                            );
                        });
                        if let Some(children) = self.children_map.get(&Some(l.id.clone())) {
                            if !children.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("Children")
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    for &cidx in children {
                                        if dep_chip(
                                            ui,
                                            &self.m.layers[cidx].id,
                                            BadgeTone::Neutral,
                                        )
                                        .clicked()
                                        {
                                            jump = Some(Selection::Layer(cidx));
                                        }
                                    }
                                });
                            }
                        }
                        widgets::divider(ui);
                        kv_row(ui, "Image", &l.image);
                        kv_row(ui, "Shader", &l.shader);
                        kv_row(ui, "Z-order", &l.z.to_string());
                    });

                    widgets::section_card(ui, Some("TRANSFORM"), |ui| {
                        kv_row(
                            ui,
                            "Offset",
                            &format!("{:.4}, {:.4}", l.offset[0], l.offset[1]),
                        );
                        kv_row(
                            ui,
                            "Pivot",
                            &format!("{:.4}, {:.4}", l.pivot[0], l.pivot[1]),
                        );
                        kv_row(ui, "Rotation", &format!("{:.2}°", l.rotation));
                        kv_row(ui, "Scale", &format!("{:.3}", l.scale));
                        kv_row(ui, "Opacity", &format!("{:.2}", l.opacity));
                    });

                    if l.mask.is_some()
                        || l.clip.is_some()
                        || l.rim.is_some()
                        || l.bounds.is_some()
                    {
                        widgets::section_card(ui, Some("MASKS & BOUNDS"), |ui| {
                            if let Some(m) = &l.mask {
                                kv_row(ui, "Motion mask", m);
                            }
                            if let Some(c) = &l.clip {
                                kv_row(ui, "Visibility clip", c);
                            }
                            if let Some(r) = &l.rim {
                                kv_row(ui, "Rim silhouette", r);
                            }
                            if let Some([x0, y0, x1, y1]) = l.bounds {
                                kv_row(
                                    ui,
                                    "Bounds",
                                    &format!("[{x0:.3}, {y0:.3}, {x1:.3}, {y1:.3}]"),
                                );
                            }
                        });
                    }

                    widgets::section_card(
                        ui,
                        Some(&format!("MOTION BINDINGS ({})", l.deformers.len())),
                        |ui| {
                            if l.deformers.is_empty() {
                                ui.label(
                                    RichText::new("No deformers bound to this layer.")
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            } else {
                                for (di, d) in l.deformers.iter().enumerate() {
                                    if di > 0 {
                                        widgets::divider(ui);
                                    }
                                    ui.horizontal(|ui| {
                                        let resolved = self.resolve_signal(&d.input);
                                        let tone = if resolved.is_some() {
                                            BadgeTone::Accent
                                        } else {
                                            BadgeTone::Neutral
                                        };
                                        if dep_chip(ui, &d.input, tone).clicked() {
                                            if let Some((target, _)) = resolved {
                                                jump = Some(target);
                                            }
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let mut parts = Vec::new();
                                                if d.shift[0] != 0.0 || d.shift[1] != 0.0 {
                                                    parts.push(format!(
                                                        "shift ({:.4}, {:.4})",
                                                        d.shift[0], d.shift[1]
                                                    ));
                                                }
                                                if d.degrees != 0.0 {
                                                    parts.push(format!("rot {:.2}°", d.degrees));
                                                }
                                                if d.scale != 0.0 {
                                                    parts.push(format!("scale {:.3}", d.scale));
                                                }
                                                ui.label(
                                                    RichText::new(if parts.is_empty() {
                                                        "identity".to_owned()
                                                    } else {
                                                        parts.join(" · ")
                                                    })
                                                    .size(11.5)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                            },
                                        );
                                    });
                                }
                            }
                        },
                    );

                    widgets::section_card(ui, Some("SHADER PARAMS & SIGNALS"), |ui| {
                        kv_row(
                            ui,
                            "params",
                            &format!(
                                "[{}, {}, {}, {}]",
                                l.params[0], l.params[1], l.params[2], l.params[3]
                            ),
                        );
                        if !l.signals.is_empty() {
                            widgets::divider(ui);
                            ui.label(
                                RichText::new("Signals")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for s in &l.signals {
                                    let resolved = self.resolve_signal(s);
                                    let tone = if resolved.is_some() {
                                        BadgeTone::Accent
                                    } else {
                                        BadgeTone::Neutral
                                    };
                                    if dep_chip(ui, s, tone).clicked() {
                                        if let Some((target, _)) = resolved {
                                            jump = Some(target);
                                        }
                                    }
                                }
                            });
                        }
                    });
                }
                Selection::Face => {
                    widgets::pane_header(ui, "Face & Neck", Some("Landmarks in art coordinates"));
                    widgets::section_card(ui, Some("NECK PIVOT"), |ui| {
                        kv_row(
                            ui,
                            "Neck",
                            &format!("{:.1}, {:.1}", self.m.neck[0], self.m.neck[1]),
                        );
                    });
                    if let Some(f) = &self.m.face {
                        widgets::section_card(ui, Some("EYES"), |ui| {
                            kv_row(
                                ui,
                                "Left eye",
                                &format!("{:.1}, {:.1}", f.eyes.left[0], f.eyes.left[1]),
                            );
                            kv_row(
                                ui,
                                "Right eye",
                                &format!("{:.1}, {:.1}", f.eyes.right[0], f.eyes.right[1]),
                            );
                            kv_row(ui, "Width", &format!("{:.1}", f.eyes.width));
                        });
                        widgets::section_card(ui, Some("MOUTH & SKIN"), |ui| {
                            kv_row(
                                ui,
                                "Position",
                                &format!("{:.1}, {:.1}", f.mouth.at[0], f.mouth.at[1]),
                            );
                            kv_row(ui, "Width", &format!("{:.1}", f.mouth.width));
                            kv_row(ui, "Curve", &format!("{:.1}", f.mouth.curve));
                            widgets::divider(ui);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Skin color")
                                        .size(12.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(&f.skin)
                                                .size(12.0)
                                                .monospace()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        if let Some(col) = parse_hex_color(&f.skin) {
                                            let (r, _) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect(
                                                r,
                                                CornerRadius::same(4),
                                                col,
                                                Stroke::new(1.0_f32, theme::CARD_BORDER),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                    },
                                );
                            });
                        });
                    } else {
                        widgets::section_card(ui, Some("FACE"), |ui| {
                            ui.label(
                                RichText::new("No face animation configured for this model.")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                }
                Selection::Node(idx) => {
                    let Some(n) = self.m.nodes.get(idx).cloned() else {
                        return;
                    };
                    let (kind_str, tone) = kind_label(n.kind);
                    widgets::pane_header(ui, &n.id, Some("Physics node"));
                    widgets::section_card(ui, Some("PARAMETERS"), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Type")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    widgets::badge(ui, tone, kind_str, false);
                                },
                            );
                        });
                        kv_row(ui, "Frequency (Hz)", &n.hz.to_string());
                        if let Some(d) = &n.damping {
                            kv_row(ui, "Damping", &d.to_string());
                        }
                        if let Some(len) = n.length {
                            kv_row(ui, "Length", &format!("{len}"));
                        }
                        if let Some(gate) = &n.paused {
                            kv_row(ui, "Paused while", gate);
                        }
                    });
                    widgets::section_card(ui, Some("INPUT EXPRESSION"), |ui| {
                        ui.monospace(&n.input);
                        let deps: Vec<(Selection, String)> = n
                            .input
                            .split_whitespace()
                            .filter_map(|t| self.resolve_signal(t))
                            .collect();
                        if !deps.is_empty() {
                            widgets::divider(ui);
                            ui.label(
                                RichText::new("Depends on")
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for (target, label) in deps {
                                    if dep_chip(ui, &label, BadgeTone::Accent).clicked() {
                                        jump = Some(target);
                                    }
                                }
                            });
                        }
                    });
                    let used_by = self.usages_of(&n.id);
                    draw_used_by_card(ui, &used_by, &mut jump);
                }
                Selection::Action(idx) => {
                    let Some(a) = self.m.actions.get(idx).cloned() else {
                        return;
                    };
                    let kind = match (&a.signal, a.toggle) {
                        (_, true) => "Switch (toggle)",
                        (Some(_), false) => "One-shot",
                        (None, false) => "Built-in",
                    };
                    widgets::pane_header(ui, &a.label, Some("Action"));
                    widgets::section_card(ui, Some("DEFINITION"), |ui| {
                        kv_row(ui, "Type", kind);
                        kv_row(ui, "Signal", a.signal.as_deref().unwrap_or("none"));
                        kv_row(ui, "Duration", &format!("{} s", a.duration));
                        kv_row(ui, "Alternate", if a.alternate { "Yes" } else { "No" });
                        kv_row(ui, "Automatic", if a.automatic { "Yes" } else { "No" });
                    });
                    if let Some(sig) = &a.signal {
                        let used_by = self.usages_of(sig);
                        draw_used_by_card(ui, &used_by, &mut jump);
                    }
                }
                Selection::Control(idx) => {
                    let Some(c) = self.m.controls.get(idx).cloned() else {
                        return;
                    };
                    let sig = format!("ctl.{}", c.id);
                    widgets::pane_header(ui, &c.label, Some(&format!("Control · {sig}")));
                    widgets::section_card(ui, Some("RANGE"), |ui| {
                        kv_row(ui, "Signal", &sig);
                        kv_row(ui, "Min", &format!("{}", c.min));
                        kv_row(ui, "Max", &format!("{}", c.max));
                        kv_row(ui, "Default", &format!("{}", c.default));
                    });
                    let used_by = self.usages_of(&sig);
                    draw_used_by_card(ui, &used_by, &mut jump);
                }
                Selection::Output(idx) => {
                    let Some(expr) = self.m.outputs.get(idx).cloned() else {
                        return;
                    };
                    widgets::pane_header(ui, &format!("Output #{}", idx + 1), Some("Shader output"));
                    widgets::section_card(ui, Some("EXPRESSION"), |ui| {
                        ui.monospace(&expr);
                    });
                }
                Selection::Pulse(idx) => {
                    let Some(p) = self.m.pulses.get(idx).cloned() else {
                        return;
                    };
                    widgets::pane_header(ui, &p.id, Some("Pulse"));
                    widgets::section_card(ui, Some("TIMING"), |ui| {
                        kv_row(ui, "Interval", &format!("{} s", p.interval));
                        kv_row(ui, "Variation", &format!("± {} s", p.variation));
                        kv_row(ui, "Rate", &format!("{}", p.rate));
                        kv_row(ui, "Lead", &format!("{} s", p.lead));
                        kv_row(ui, "Duration", &format!("{} s", p.duration));
                    });
                    let used_by = self.usages_of(&p.id);
                    draw_used_by_card(ui, &used_by, &mut jump);
                }
            });

        if let Some(target) = jump {
            self.selection = target;
        }
    }
}

impl Editor {
    /// Draws the 3-pane Studio workspace. Returns `true` if the user clicked Reload.
    pub(super) fn draw(
        &mut self,
        ctx: &egui::Context,
        shared: &Shared,
        id: &str,
        preview_tex: Option<egui::TextureId>,
    ) -> bool {
        let mut reload_requested = false;
        let Ok(dir) = models::folder(&shared.file, id) else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("No model selected.")
                            .size(14.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            });
            return false;
        };

        // Looking at the files costs time, so not on every frame.
        let due = self
            .checked
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(300))
            || self.seen.as_ref().is_none_or(|(d, _)| *d != dir);
        if due {
            self.checked = Some(Instant::now());
            let now = (dir.clone(), loader::stamp(&dir));
            if self.seen.as_ref() != Some(&now) {
                self.seen = Some(now);
                self.reload(shared, id, dir.clone());
            }
        }
        ctx.request_repaint_after(Duration::from_millis(300));

        // Left pane: Component Tree + pinned bottom toolbar
        egui::SidePanel::left("studio_tree")
            .resizable(true)
            .default_width(270.0)
            .min_width(220.0)
            .max_width(420.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR_BG)
                    .inner_margin(Margin::symmetric(12, 12))
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER)),
            )
            .show(ctx, |ui| {
                if !self.notice.is_empty() {
                    widgets::callout(ui, BadgeTone::Live, &self.notice);
                    ui.add_space(6.0);
                }
                if let Some(v) = self.view.as_mut() {
                    v.draw_tree_pane(ui, 44.0);
                }
                ui.add_space(6.0);
                widgets::divider(ui);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::action_button(ui, "Folder", ButtonVariant::Secondary)
                        .on_hover_text("Open character folder")
                        .clicked()
                    {
                        platform::open(&dir.to_string_lossy());
                    }
                    if widgets::action_button(ui, "Rescan", ButtonVariant::Secondary)
                        .on_hover_text("Rescan character folder list")
                        .clicked()
                    {
                        if let Ok(list) = models::scan(&shared.file) {
                            shared.report(json!({"models":list}));
                        }
                    }
                    if widgets::action_button(ui, "Reload", ButtonVariant::Secondary)
                        .on_hover_text("Reload active model from disk")
                        .clicked()
                    {
                        self.seen = None;
                        reload_requested = true;
                    }
                });
            });

        // Right pane: Read-only Inspector
        egui::SidePanel::right("studio_inspector")
            .resizable(true)
            .default_width(340.0)
            .min_width(270.0)
            .max_width(480.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::CONTENT_PANEL_BG)
                    .inner_margin(Margin::symmetric(16, 14))
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER)),
            )
            .show(ctx, |ui| {
                if let Some(v) = self.view.as_mut() {
                    v.draw_inspector_pane(ui);
                }
                if self.modified.is_some() {
                    ui.add_space(8.0);
                    ui.collapsing("Advanced", |ui| self.reset_controls(ui, shared, id));
                }
            });

        // Center pane: Layer / Model Viewport
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                if let Some(v) = self.view.as_mut() {
                    v.draw_viewport(ui, preview_tex);
                }
            });

        reload_requested
    }

    fn reload(&mut self, shared: &Shared, id: &str, dir: PathBuf) {
        self.notice.clear();
        self.confirm_reset = false;
        self.modified = models::bundled_dir()
            .is_some_and(|b| models::differs_from_shipped(&b, &shared.file, id))
            .then(|| dir.clone());
        let previous = self.view.take().filter(|v| v.dir == dir);
        match View::load(dir) {
            Ok(mut v) => {
                if let Some(old) = previous {
                    v.shown = old.shown;
                    v.show_pivot = old.show_pivot;
                    v.show_bounds = old.show_bounds;
                    v.filter = old.filter;
                    v.collapsed_layers = old.collapsed_layers;
                    v.selection = match old.selection {
                        Selection::Layer(i) => {
                            let old_id = old.m.layers.get(i).map(|l| &l.id);
                            v.m.layers
                                .iter()
                                .position(|l| Some(&l.id) == old_id)
                                .map_or(Selection::Overview, Selection::Layer)
                        }
                        Selection::Node(i) => {
                            let old_id = old.m.nodes.get(i).map(|n| &n.id);
                            v.m.nodes
                                .iter()
                                .position(|n| Some(&n.id) == old_id)
                                .map_or(Selection::Overview, Selection::Node)
                        }
                        Selection::Face => Selection::Face,
                        other => other,
                    };
                }
                self.view = Some(v);
            }
            Err(e) => self.notice = e.to_string(),
        }
    }

    fn reset_controls(&mut self, ui: &mut egui::Ui, shared: &Shared, id: &str) {
        if !self.confirm_reset {
            self.confirm_reset = ui.button("Reset to original…").clicked();
            return;
        }
        ui.label("Replace this model with the shipped original? A backup is kept in the replaced/ folder.");
        ui.horizontal(|ui| {
            if ui.button("Reset").clicked() {
                let result = models::bundled_dir()
                    .ok_or_else(|| anyhow::anyhow!("Shipped characters not found"))
                    .and_then(|b| models::reset(&b, &shared.file, id));
                match result {
                    Ok(()) => {
                        self.seen = None;
                    }
                    Err(error) => self.notice = format!("{error:#}"),
                }
                self.confirm_reset = false;
            }
            if ui.button("Cancel").clicked() {
                self.confirm_reset = false;
            }
        });
    }
}

fn tree_group(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    default_open: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::CollapsingHeader::new(
        RichText::new(title)
            .size(11.5)
            .strong()
            .color(theme::TEXT_SECONDARY),
    )
    .id_salt(id_salt)
    .default_open(default_open)
    .show(ui, add_contents);
}

fn draw_node_icon(p: &egui::Painter, center: Pos2, icon: NodeIcon, color: Color32) {
    let s = Stroke::new(1.3_f32, color);
    match icon {
        NodeIcon::Diamond => {
            let r = 4.0;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x, center.y - r),
                    Pos2::new(center.x + r, center.y),
                    Pos2::new(center.x, center.y + r),
                    Pos2::new(center.x - r, center.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        NodeIcon::Folder => {
            let r = Rect::from_center_size(center, Vec2::new(8.5, 6.5));
            p.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(r.left() + 1.5, r.top() + 2.2),
                    Pos2::new(r.right() - 1.5, r.top() + 2.2),
                ],
                s,
            );
        }
        NodeIcon::Layer => {
            let r = Rect::from_center_size(center, Vec2::splat(6.5));
            p.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
        }
        NodeIcon::Dot => {
            p.circle_filled(center, 3.2, color);
        }
        NodeIcon::Ring => {
            p.circle_stroke(center, 3.6, s);
        }
        NodeIcon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - 2.5, center.y - 3.5),
                    Pos2::new(center.x + 3.5, center.y),
                    Pos2::new(center.x - 2.5, center.y + 3.5),
                ],
                color,
                Stroke::NONE,
            ));
        }
        NodeIcon::Toggle => {
            let r = Rect::from_center_size(center, Vec2::new(9.0, 5.5));
            p.rect_stroke(r, CornerRadius::same(3), s, egui::StrokeKind::Inside);
            p.circle_filled(Pos2::new(center.x + 1.8, center.y), 1.6, color);
        }
        NodeIcon::Slider => {
            p.line_segment(
                [
                    Pos2::new(center.x - 4.0, center.y),
                    Pos2::new(center.x + 4.0, center.y),
                ],
                s,
            );
            p.circle_filled(Pos2::new(center.x + 1.0, center.y), 2.2, color);
        }
        NodeIcon::Wave => {
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - 4.5, center.y + 1.5),
                    Pos2::new(center.x - 1.5, center.y - 2.5),
                    Pos2::new(center.x + 1.5, center.y + 2.5),
                    Pos2::new(center.x + 4.5, center.y - 1.5),
                ],
                s,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tree_row(
    ui: &mut egui::Ui,
    depth: usize,
    icon: NodeIcon,
    icon_color: Color32,
    label: &str,
    meta: Option<&str>,
    selected: bool,
    expanded: Option<bool>,
) -> egui::Response {
    let height = 26.0;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let p = ui.painter();

    if selected {
        p.rect(
            rect,
            CornerRadius::same(6),
            theme::ACCENT_TINT,
            Stroke::new(1.0_f32, theme::ACCENT_BORDER),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(6), theme::BG_BUTTON);
    }

    for d in 0..depth {
        let x = rect.left() + 12.0 + d as f32 * 14.0;
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, theme::DIVIDER),
        );
    }

    let mut x = rect.left() + 8.0 + depth as f32 * 14.0;
    if let Some(is_open) = expanded {
        let c = Pos2::new(x + 4.0, rect.center().y);
        let pts = if is_open {
            vec![
                Pos2::new(c.x - 3.0, c.y - 1.5),
                Pos2::new(c.x + 3.0, c.y - 1.5),
                Pos2::new(c.x, c.y + 2.5),
            ]
        } else {
            vec![
                Pos2::new(c.x - 1.5, c.y - 3.0),
                Pos2::new(c.x + 2.5, c.y),
                Pos2::new(c.x - 1.5, c.y + 3.0),
            ]
        };
        p.add(egui::Shape::convex_polygon(
            pts,
            theme::TEXT_MUTED,
            Stroke::NONE,
        ));
    }
    x += 14.0;

    draw_node_icon(p, Pos2::new(x + 5.0, rect.center().y), icon, icon_color);
    x += 16.0;

    let mut right = rect.right() - 8.0;
    if let Some(m) = meta {
        let galley = p.layout_no_wrap(
            m.to_owned(),
            egui::FontId::monospace(10.0),
            theme::TEXT_MUTED,
        );
        right -= galley.size().x;
        p.galley(
            Pos2::new(right, rect.center().y - galley.size().y / 2.0),
            galley,
            theme::TEXT_MUTED,
        );
        right -= 6.0;
    }

    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        egui::FontId::proportional(12.0),
        theme::TEXT_PRIMARY,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(0.0));
    let text = p.layout_job(job);
    p.galley(
        Pos2::new(x, rect.center().y - text.size().y / 2.0),
        text,
        theme::TEXT_PRIMARY,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn kv_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(12.0).color(theme::TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .size(12.0)
                    .monospace()
                    .color(theme::TEXT_PRIMARY),
            );
        });
    });
}

fn dep_chip(ui: &mut egui::Ui, label: &str, tone: BadgeTone) -> egui::Response {
    let (bg, fg, border) = match tone {
        BadgeTone::Accent => (theme::ACCENT_TINT, theme::ACCENT_TEXT, theme::ACCENT_BORDER),
        _ => (theme::BG_BUTTON, theme::TEXT_PRIMARY, theme::CARD_BORDER),
    };
    let btn = egui::Button::new(RichText::new(label).size(11.0).monospace().color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(0.0, 22.0));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn draw_used_by_card(
    ui: &mut egui::Ui,
    used_by: &[(Selection, String)],
    jump: &mut Option<Selection>,
) {
    widgets::section_card(ui, Some(&format!("USED BY ({})", used_by.len())), |ui| {
        if used_by.is_empty() {
            ui.label(
                RichText::new("No other nodes or layers reference this directly.")
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (target, label) in used_by {
                    if dep_chip(ui, label, BadgeTone::Accent).clicked() {
                        *jump = Some(target.clone());
                    }
                }
            });
        }
    });
}

fn draw_checkerboard(painter: &egui::Painter, rect: Rect, cell: f32) {
    let c1 = Color32::from_rgb(0x16, 0x16, 0x20);
    let c2 = Color32::from_rgb(0x1e, 0x1e, 0x2a);
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    let clip = painter.with_clip_rect(rect);
    for r in 0..rows {
        for c in 0..cols {
            let x0 = rect.left() + c as f32 * cell;
            let y0 = rect.top() + r as f32 * cell;
            let tile = Rect::from_min_size(Pos2::new(x0, y0), Vec2::splat(cell));
            clip.rect_filled(tile, 0.0, if (r + c) % 2 == 0 { c1 } else { c2 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn viewing_never_writes_to_the_package() {
        let dir = std::env::temp_dir().join(format!("rig-view-{}", std::process::id()));
        let file = dir.join("settings.json");
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("character");
        models::seed(&shipped, &file).unwrap();
        let package = models::folder(&file, "starlight-layered").unwrap();
        let snapshot = || {
            let mut files: Vec<_> = fs::read_dir(&package)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| (p.clone(), fs::read(p).unwrap()))
                .collect();
            files.sort();
            files
        };
        let before = snapshot();
        let mut view = View::load(package.clone()).unwrap();
        let ctx = egui::Context::default();
        for i in 0..view.m.layers.len() {
            view.selection = Selection::Layer(i);
            view.textures = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::SidePanel::left("t").show(ctx, |ui| view.draw_tree_pane(ui, 44.0));
                egui::SidePanel::right("i").show(ctx, |ui| view.draw_inspector_pane(ui));
                egui::CentralPanel::default().show(ctx, |ui| view.draw_viewport(ui, None));
            });
        }
        assert!(before == snapshot());
        fs::remove_dir_all(dir).unwrap();
    }
}
