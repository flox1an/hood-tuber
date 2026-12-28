//! Right pane: what is selected, and what depends on it.
use super::view::{Selection, View};
use crate::{
    engine::package::NodeKind,
    ui::{
        theme,
        widgets::{self, BadgeTone},
    },
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, Vec2};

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
    pub(super) fn draw_inspector_pane(&mut self, ui: &mut egui::Ui) {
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
