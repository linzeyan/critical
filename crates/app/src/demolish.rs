use critical_core::demolition::{self, Charge};
use critical_core::readout;
use critical_core::session::{Preview, Session, Target};
use critical_core::text::{charge_name, limit_text, plan_text, spot_title, tally_text};
use egui::{Align, Color32, CornerRadius, Margin, RichText, Stroke, Ui, pos2, vec2};

use crate::paint::pos;
use crate::theme::{self, *};

fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text)
            .font(theme::bold(13.0))
            .color(GRAPHITE_SOFT),
    );
}

pub fn tools(app: &mut Session, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let (target, charge, armed) = (d.target, d.charge, d.armed());
    let (count, summary) = (d.plan.len(), plan_text(&d.plan));

    section_title(ui, "要炸的橋");
    let mut next = None;
    ui.horizontal(|ui| {
        for (t, text) in [(Target::Level, "關卡"), (Target::Sandbox, "我的設計")] {
            let b = egui::Button::selectable(target == t, text).min_size(vec2(84.0, 30.0));
            if ui.add(b).clicked() && target != t {
                next = Some(t);
            }
        }
    });
    let note = readout::target_note(target);
    ui.label(
        RichText::new(note)
            .font(theme::body(12.0))
            .color(GRAPHITE_SOFT),
    );

    ui.add_space(10.0);
    ui.separator();
    section_title(ui, "炸藥");
    let mut picked = None;
    ui.add_enabled_ui(armed, |ui| {
        for c in Charge::ALL {
            let text = format!("{}  {} 點", charge_name(c), c.points());
            let b = egui::Button::selectable(charge == c, text)
                .min_size(vec2(ui.available_width(), 30.0));
            if ui.add(b).on_hover_text(limit_text(c)).clicked() {
                picked = Some(c);
            }
            ui.label(
                RichText::new(limit_text(c))
                    .font(theme::body(11.5))
                    .color(MUTED),
            );
            ui.add_space(2.0);
        }
    });

    ui.add_space(8.0);
    ui.separator();
    section_title(ui, "已放的炸藥");
    ui.horizontal(|ui| {
        ui.label(RichText::new(summary).font(theme::bold(15.0)));
    });
    let mut clear = false;
    if ui
        .add_enabled(count > 0 && armed, egui::Button::new("清除炸藥"))
        .clicked()
    {
        clear = true;
    }

    if let Some(t) = next {
        app.start_demolish(t);
    } else if let Some(c) = picked {
        app.pick_charge(c);
    }
    if clear {
        app.clear_charges();
    }
}

pub fn inspector(app: &mut Session, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    section_title(ui, &format!("場地 {} · {}", app.site.number, app.site.name));
    ui.add_space(2.0);
    let Some((title, detail, rule)) = readout::goal_text(app) else {
        return;
    };
    egui::Frame::new()
        .fill(PAPER)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(theme::bold(20.0)));
            ui.label(RichText::new(detail).color(GRAPHITE_SOFT));
            ui.add_space(4.0);
            ui.label(RichText::new(rule).font(theme::body(11.5)).color(MUTED));
        });

    if let Some(level) = d.level {
        ui.add_space(10.0);
        section_title(ui, "成績");
        let best = app.store.demolition_best(app.site.id);
        egui::Frame::new()
            .fill(PAPER)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                kv(ui, "★ 門檻", "達成目標".to_string());
                kv(ui, "★★ 門檻", format!("≤ {} 點", level.good));
                kv(ui, "★★★ 門檻", format!("≤ {} 點", level.par));
                kv(
                    ui,
                    "你的最佳",
                    best.map_or("—".into(), |p| format!("{p} 點")),
                );
            });
    }

    ui.add_space(10.0);
    section_title(ui, "怎麼玩");
    for line in readout::HOW_TO_DEMOLISH {
        ui.label(RichText::new(line).color(GRAPHITE_SOFT));
        ui.add_space(2.0);
    }
}

fn kv(ui: &mut Ui, key: &str, value: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).color(GRAPHITE_SOFT));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value));
        });
    });
}

pub fn bar(app: &mut Session, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let Some((state, hint)) = readout::blast_state(app) else {
        return;
    };
    if crate::panels::is_compact(ui) {
        let (charge, armed) = (d.charge, d.armed());
        ui.horizontal(|ui| ui.label(RichText::new(state)));
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(armed, |ui| {
                for c in Charge::ALL {
                    let text = format!("{}  {} 點", charge_name(c), c.points());
                    let b = egui::Button::selectable(charge == c, text).min_size(vec2(0.0, 32.0));
                    if ui.add(b).on_hover_text(limit_text(c)).clicked() {
                        picked = Some(c);
                    }
                }
            });
        });
        if let Some(c) = picked {
            app.pick_charge(c);
        }
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(state));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(hint).color(MUTED));
        });
    });
}

enum CardAction {
    Add(Charge),
    Remove(Charge),
    Drop,
    Close,
}

fn spot_card(app: &mut Session, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let Some(spot) = d.selected else { return };
    let Some(stack) = d.plan.get(&spot).copied() else {
        return;
    };
    let view = Preview::of(d, spot, false);
    let bounds = ui.max_rect();
    let compact = crate::panels::is_compact(ui);
    let key = if compact {
        vec2(40.0, 36.0)
    } else {
        vec2(30.0, 28.0)
    };
    let size = vec2(
        if compact { 252.0 } else { 232.0 },
        if compact { 286.0 } else { 244.0 },
    );
    let anchor = pos(app.camera.to_screen(spot.at(&d.design))) + vec2(18.0, 18.0);
    let at = pos2(
        anchor
            .x
            .min(bounds.right() - size.x - 8.0)
            .max(bounds.left() + 8.0),
        anchor
            .y
            .min(bounds.bottom() - size.y - 8.0)
            .max(bounds.top() + 8.0),
    );
    let mut action = None;
    egui::Area::new(egui::Id::unique("demolition-spot"))
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, GRID))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 3],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(24),
                })
                .show(ui, |ui| {
                    ui.set_width(size.x - 24.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(spot_title(&d.design, spot)).font(theme::bold(14.0)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new("✕").frame(false).min_size(key))
                                .accessible_name("關閉")
                                .clicked()
                            {
                                action = Some(CardAction::Close);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    for c in Charge::ALL {
                        let n = stack.count(c);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(charge_name(c)));
                            ui.label(
                                RichText::new(format!("{} 點", c.points()))
                                    .font(theme::body(11.5))
                                    .color(GRAPHITE_SOFT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                let more = ui
                                    .add_enabled(
                                        n < demolition::STACK_MAX,
                                        egui::Button::new("+").min_size(key),
                                    )
                                    .accessible_name(format!("多一顆{}", charge_name(c)));
                                if more.clicked() {
                                    action = Some(CardAction::Add(c));
                                }
                                ui.add_sized(
                                    vec2(24.0, key.y),
                                    egui::Label::new(
                                        RichText::new(n.to_string()).font(theme::mono(14.0)),
                                    ),
                                );
                                let less = ui
                                    .add_enabled(n > 0, egui::Button::new("−").min_size(key))
                                    .accessible_name(format!("少一顆{}", charge_name(c)));
                                if less.clicked() {
                                    action = Some(CardAction::Remove(c));
                                }
                            });
                        });
                    }
                    ui.add_space(4.0);
                    let (cut, weak) = view.tally();
                    ui.label(RichText::new(tally_text(cut, weak)).color(GRAPHITE_SOFT));
                    if weak > 0 {
                        ui.label(
                            RichText::new("有缺口的桿件撐不住重新分配的受力就會斷")
                                .font(theme::body(11.5))
                                .color(GRAPHITE_SOFT),
                        );
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(egui::Button::new("拿掉這處的炸藥").min_size(vec2(0.0, key.y)))
                        .clicked()
                    {
                        action = Some(CardAction::Drop);
                    }
                });
        });
    match action {
        Some(CardAction::Add(c)) => app.add_charge(spot, c),
        Some(CardAction::Remove(c)) => app.remove_charge(spot, Some(c)),
        Some(CardAction::Drop) => app.remove_spot(spot),
        Some(CardAction::Close) => app.deselect_spot(),
        None => {}
    }
}

pub fn result(app: &mut Session, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    if d.blast.is_none() {
        return spot_card(app, ui);
    }
    let Some(card) = readout::blast_card(app) else {
        return;
    };
    let (again, clear) = crate::panels::show_card(ui, &card);
    if again {
        app.rearm();
    } else if clear {
        app.clear_charges();
    }
}
