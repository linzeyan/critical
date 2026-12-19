use critical_core::demolition::{self, Charge, FALL_DROP};
use critical_core::session::{Preview, Session, Target};
use critical_core::text::{charge_name, limit_text, plan_text, spot_title, star_text, tally_text};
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
    let note = match target {
        Target::Level => {
            "這個場地的爆破關卡橋：每格都有交叉斜桿，單獨一顆小號炸不垮。達成目標就記成績，用的點數越少星越多。"
        }
        Target::Sandbox => "你畫的設計，複製一份來炸，不會改到原本的設計，也不計分。",
    };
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
    let title = match d.target {
        Target::Level => d.goal.title(&app.site).to_string(),
        Target::Sandbox => "沙盒".to_string(),
    };
    egui::Frame::new()
        .fill(PAPER)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(theme::bold(20.0)));
            let detail = match d.target {
                Target::Level => d.goal.detail(&app.site),
                Target::Sandbox => "看看要炸哪幾根，整段橋面才會掉進河谷。".to_string(),
            };
            ui.label(RichText::new(detail).color(GRAPHITE_SOFT));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "橋面中點比原本低 {FALL_DROP:.0} m 以上算掉下去；留在原位的要低不到 0.3 m。"
                ))
                .font(theme::body(11.5))
                .color(MUTED),
            );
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
    for line in [
        "選炸藥大小，點桿件上任何位置或節點放下去。點已放的炸藥可以調整那裡放幾顆，右鍵拿掉一顆。",
        "炸藥像切割索一樣繞桿件一圈，從四面同時切進去，離炸點越遠切得越淺，疊放的切深相加：方管切過管壁、實心棒切到中心就斷開，沒切斷就只剩缺口內的斷面受力。放在節點上，交會的桿件都會切到。",
        "切斷之後，剩下的桿件重算受力：不穩定或超載就會一路垮下去。",
    ] {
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
    let state = match &d.blast {
        None if d.plan.is_empty() => "還沒放炸藥".to_string(),
        None => format!("炸藥 {}", plan_text(&d.plan)),
        Some(b) if b.verdict.is_none() => "引爆中…".to_string(),
        Some(b) => format!("引爆完成，用了 {} 點", b.points),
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
            let hint = if d.armed() {
                "點桿件或節點放炸藥　右鍵拿掉　[ ] 換大小　Esc 回到設計"
            } else {
                "R 重新放炸藥　Esc 回到設計"
            };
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
    let Some(b) = &d.blast else {
        return spot_card(app, ui);
    };
    let Some(v) = &b.verdict else { return };
    let rect = ui.max_rect();
    let mut again = false;
    let mut clear = false;
    let n = v.drops.len();
    egui::Area::new(egui::Id::unique("demolition-result"))
        .fixed_pos(egui::pos2(rect.center().x - 170.0, rect.top() + 18.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, GRID))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(16))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(28),
                })
                .show(ui, |ui| {
                    ui.set_width(308.0);
                    match d.level {
                        Some(level) if v.achieved => {
                            let stars = level.stars(b.points, true);
                            ui.label(
                                RichText::new("目標達成")
                                    .font(theme::bold(18.0))
                                    .color(PASS),
                            );
                            ui.label(
                                RichText::new(star_text(stars))
                                    .font(theme::body(24.0))
                                    .color(SAFETY_DEEP),
                            );
                            ui.label(
                                RichText::new(format!("用了 {} 點炸藥", b.points))
                                    .font(theme::bold(15.0)),
                            );
                            let next = match stars {
                                3 => "最少點數。換一個場地挑戰看看".to_string(),
                                2 => format!("壓到 {} 點以下可以拿到三顆星", level.par),
                                _ => format!("壓到 {} 點以下可以拿到兩顆星", level.good),
                            };
                            ui.label(RichText::new(next).color(GRAPHITE_SOFT));
                        }
                        Some(_) => {
                            ui.label(
                                RichText::new("沒有達成目標")
                                    .font(theme::bold(17.0))
                                    .color(GRAPHITE),
                            );
                            let (stayed, extra) = v.misses(&d.goal);
                            let mut lines = Vec::new();
                            if v.fallen() == 0 && extra == 0 {
                                lines.push(
                                    "剩下的桿件還撐得住，橋沒有倒。試試切斷別的桿件。".to_string(),
                                );
                            } else {
                                if stayed > 0 {
                                    lines.push(format!("還有 {stayed} 格該掉的橋面沒掉下去。"));
                                }
                                if extra > 0 {
                                    lines.push(format!("多垮了 {extra} 格該留著的橋面。"));
                                }
                            }
                            ui.label(RichText::new(lines.join("\n")).color(GRAPHITE_SOFT));
                        }
                        None => {
                            ui.label(
                                RichText::new(format!("橋面掉了 {} / {n} 格", v.fallen()))
                                    .font(theme::bold(18.0)),
                            );
                            ui.label(
                                RichText::new(format!("用了 {} 點炸藥。沙盒不計分。", b.points))
                                    .color(GRAPHITE_SOFT),
                            );
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if crate::panels::primary_button(ui, "重新放炸藥", true).clicked() {
                            again = true;
                        }
                        if ui.button("清除炸藥").clicked() {
                            clear = true;
                        }
                    });
                });
        });
    if again {
        app.rearm();
    } else if clear {
        app.clear_charges();
    }
}
