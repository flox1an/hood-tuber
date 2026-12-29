//! Left pane: everything the package consists of.
use super::view::{Selection, View};
use crate::{
    engine::package::NodeKind,
    ui::{
        theme,
        widgets::{self, BadgeTone},
    },
};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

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

impl View {
    pub(super) fn draw_tree_pane(&mut self, ui: &mut egui::Ui, reserved_bottom: f32) {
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
            widgets::text_field(&mut self.filter, "Filter layers, springs, signals…")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);

        let mut picked = None;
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
                        let roots = self.children_map.get(&None).cloned().unwrap_or_default();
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

                let m = &self.m;
                let picked = &mut picked;
                let nodes =
                    m.nodes.iter().enumerate().filter(|(_, n)| {
                        self.matches_filter(&n.id) || self.matches_filter(&n.input)
                    });
                item_group(
                    ui,
                    "nodes",
                    "Springs & Physics",
                    &self.selection,
                    picked,
                    nodes.map(|(i, n)| Item {
                        selection: Selection::Node(i),
                        icon: NodeIcon::Dot,
                        color: match n.kind {
                            NodeKind::Spring => theme::ACCENT_TEXT,
                            NodeKind::Trail => theme::AMBER_TEXT,
                            NodeKind::Pendulum => theme::SUCCESS,
                        },
                        label: n.id.clone(),
                        meta: format!("{} Hz", n.hz),
                    }),
                );
                let actions = m.actions.iter().enumerate().filter(|(_, a)| {
                    self.matches_filter(&a.label)
                        || a.signal.as_deref().is_some_and(|s| self.matches_filter(s))
                });
                item_group(
                    ui,
                    "actions",
                    "Actions",
                    &self.selection,
                    picked,
                    actions.map(|(i, a)| Item {
                        selection: Selection::Action(i),
                        icon: if a.toggle {
                            NodeIcon::Toggle
                        } else {
                            NodeIcon::Play
                        },
                        color: theme::TEXT_SECONDARY,
                        label: a.label.clone(),
                        meta: match (a.toggle, &a.signal) {
                            (true, _) => "switch",
                            (_, Some(_)) => "shot",
                            _ => "built-in",
                        }
                        .to_owned(),
                    }),
                );
                let controls =
                    m.controls.iter().enumerate().filter(|(_, c)| {
                        self.matches_filter(&c.id) || self.matches_filter(&c.label)
                    });
                item_group(
                    ui,
                    "controls",
                    "Controls",
                    &self.selection,
                    picked,
                    controls.map(|(i, c)| Item {
                        selection: Selection::Control(i),
                        icon: NodeIcon::Slider,
                        color: theme::TEXT_SECONDARY,
                        label: c.label.clone(),
                        meta: format!("ctl.{}", c.id),
                    }),
                );
                let outputs = m
                    .outputs
                    .iter()
                    .enumerate()
                    .filter(|(i, o)| {
                        self.matches_filter(&format!("output {}", i + 1)) || self.matches_filter(o)
                    })
                    .map(|(i, _)| Item {
                        selection: Selection::Output(i),
                        icon: NodeIcon::Play,
                        color: theme::TEXT_MUTED,
                        label: format!("Output #{}", i + 1),
                        meta: String::new(),
                    });
                let pulses = m
                    .pulses
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| self.matches_filter(&p.id))
                    .map(|(i, p)| Item {
                        selection: Selection::Pulse(i),
                        icon: NodeIcon::Wave,
                        color: theme::AMBER_TEXT,
                        label: p.id.clone(),
                        meta: format!("{}s", p.interval),
                    });
                item_group(
                    ui,
                    "outputs",
                    "Outputs & Pulses",
                    &self.selection,
                    picked,
                    outputs.chain(pulses),
                );
            });
        if let Some(selection) = picked {
            self.selection = selection;
        }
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
}

/// One line in a group of the tree.
struct Item {
    selection: Selection,
    icon: NodeIcon,
    color: Color32,
    label: String,
    meta: String,
}

/// A collapsible group; nothing at all if the filter leaves it empty.
fn item_group(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    selected: &Selection,
    picked: &mut Option<Selection>,
    items: impl Iterator<Item = Item>,
) {
    let items: Vec<Item> = items.collect();
    if items.is_empty() {
        return;
    }
    ui.add_space(4.0);
    tree_group(ui, id, &format!("{title} ({})", items.len()), false, |ui| {
        for item in items {
            let meta = Some(item.meta.as_str()).filter(|m| !m.is_empty());
            let on = item.selection == *selected;
            if tree_row(ui, 0, item.icon, item.color, &item.label, meta, on, None).clicked() {
                *picked = Some(item.selection);
            }
        }
    });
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
