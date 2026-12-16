use critical_core::{
    FixedKind, MaterialId, Outcome, SIZES_MM, Section, Shape, SiteId, Stability, Stock,
};
use egui::{
    Align, Color32, CornerRadius, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText,
    Stroke, Ui, vec2,
};

use crate::app::{App, Mode, Shared, ToastKind, Tool};
use crate::charts::{self, Axis};
use crate::store::star_text;
use crate::theme::{self, *};

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.now = ui.input(|i| i.time);
        self.fit_first_window(ui.ctx());
        let dt = ui.input(|i| i.stable_dt).min(0.05) as f64;
        self.advance(dt);
        shortcuts(self, ui);

        egui::Panel::top("top")
            .frame(bar_frame())
            .show(ui, |ui| top_bar(self, ui));
        egui::Panel::bottom("status")
            .frame(bar_frame())
            .show(ui, |ui| match self.mode {
                Mode::Design => status_bar(self, ui),
                Mode::Test => test_bar(self, ui),
                Mode::Demolish => crate::demolish::bar(self, ui),
            });
        let width = ui.ctx().content_rect().width();
        if self.store.tools_open(width) {
            egui::Panel::left("tools")
                .resizable(false)
                .exact_size(212.0)
                .frame(side_frame())
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| tools(self, ui));
                });
        }
        if self.store.inspector_open(width) {
            egui::Panel::right("inspector")
                .resizable(false)
                .exact_size(300.0)
                .frame(side_frame())
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| inspector(self, ui));
                });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            crate::canvas::show(self, ui);
            result_card(self, ui);
        });
        dialogs(self, ui.ctx());

        if let Some(t) = &self.toast {
            if t.until > self.now {
                ui.ctx()
                    .request_repaint_after_secs((t.until - self.now) as f32 + 0.05);
            } else {
                self.toast = None;
            }
        }
        if self
            .test
            .as_ref()
            .is_some_and(|t| t.playing || t.collapse.as_ref().is_some_and(|c| !c.finished()))
        {
            ui.ctx().request_repaint();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.store.last_site = Some(self.site.id.key().to_string());
        self.store.save(storage);
        self.dirty_store = false;
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(if self.dirty_store { 2 } else { 30 })
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(&mut *self)
    }
}

fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(Margin::symmetric(12, 7))
        .stroke(Stroke::new(1.0, GRID))
}

fn side_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(Margin::same(14))
        .stroke(Stroke::new(1.0, GRID))
}

fn shortcuts(app: &mut App, ui: &Ui) {
    let ctx = ui.ctx();
    if ctx.memory(|m| m.focused().is_some()) || modal_open(app) {
        return;
    }
    let cmd = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND, k);
    let cmd_shift = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
    let (redo, undo) = ctx.input_mut(|i| {
        let redo = i.consume_shortcut(&cmd_shift(Key::Z)) || i.consume_shortcut(&cmd(Key::Y));
        let undo = i.consume_shortcut(&cmd(Key::Z));
        (redo, undo)
    });
    if app.mode == Mode::Design {
        if redo {
            app.redo();
        } else if undo {
            app.undo();
        }
    }
    let pressed =
        |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command && !i.modifiers.alt);
    if pressed(Key::F) {
        app.needs_fit = true;
    }
    let width = ctx.content_rect().width();
    if pressed(Key::Num1) {
        toggle_panel(app, Side::Left, width);
    }
    if pressed(Key::Num2) {
        toggle_panel(app, Side::Right, width);
    }
    match app.mode {
        Mode::Design => {
            for tool in Tool::ALL {
                if pressed(tool.key()) {
                    app.tool = tool;
                    app.pending = None;
                }
            }
            if pressed(Key::Escape) {
                if app.pending.is_some() {
                    app.pending = None;
                } else {
                    app.selection.clear();
                }
            }
            if pressed(Key::Delete) || pressed(Key::Backspace) {
                app.delete_selection();
            }
            let g = app.grid;
            for (k, dx, dy) in [
                (Key::ArrowLeft, -g, 0.0),
                (Key::ArrowRight, g, 0.0),
                (Key::ArrowUp, 0.0, g),
                (Key::ArrowDown, 0.0, -g),
            ] {
                if pressed(k) {
                    app.nudge(dx, dy);
                }
            }
            if pressed(Key::OpenBracket) {
                app.apply_stock(Stock {
                    section: app.stock.section.step(-1),
                    ..app.stock
                });
            }
            if pressed(Key::CloseBracket) {
                app.apply_stock(Stock {
                    section: app.stock.section.step(1),
                    ..app.stock
                });
            }
            if pressed(Key::T) || pressed(Key::Enter) {
                app.start_test();
            }
            if pressed(Key::D) {
                app.start_demolish(crate::demolish::Target::Level);
            }
        }
        Mode::Test => {
            if pressed(Key::Escape) {
                app.leave_test();
            }
            if pressed(Key::Space)
                && let Some(t) = &mut app.test
            {
                t.playing = !t.playing && !t.finished;
            }
            if pressed(Key::R) {
                app.restart_test();
            }
            let step = |app: &mut App, d: f64| {
                if let Some(t) = &app.test {
                    let f = t.front + d;
                    app.scrub(f);
                }
            };
            if pressed(Key::ArrowLeft) {
                step(app, -0.5);
            }
            if pressed(Key::ArrowRight) {
                step(app, 0.5);
            }
        }
        Mode::Demolish => {
            if pressed(Key::Escape) {
                app.leave_test();
            }
            if pressed(Key::R) {
                app.rearm();
            }
            for (k, delta) in [(Key::OpenBracket, -1), (Key::CloseBracket, 1)] {
                if pressed(k)
                    && let Some(d) = &mut app.demolition
                {
                    let all = critical_core::demolition::Charge::ALL;
                    let i = all.iter().position(|c| *c == d.charge).unwrap_or(0) as i32;
                    d.charge = all[(i + delta).clamp(0, all.len() as i32 - 1) as usize];
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
}

fn toggle_panel(app: &mut App, side: Side, width: f32) {
    match side {
        Side::Left => app.store.tools_hidden = Some(app.store.tools_open(width)),
        Side::Right => app.store.inspector_hidden = Some(app.store.inspector_open(width)),
    }
    app.dirty_store = true;
    app.needs_fit = true;
}

fn panel_toggle(app: &mut App, ui: &mut Ui, side: Side) {
    let width = ui.ctx().content_rect().width();
    let (open, name, key) = match side {
        Side::Left => (app.store.tools_open(width), "工具列", "1"),
        Side::Right => (app.store.inspector_open(width), "檢視器", "2"),
    };
    let verb = if open { "收合" } else { "展開" };
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 32.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, open, format!("{verb}{name}"))
    });
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&response);
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(6),
            v.weak_bg_fill,
            v.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let icon = egui::Rect::from_center_size(rect.center(), vec2(20.0, 14.0));
        let strip = 7.0;
        let strip_rect = match side {
            Side::Left => egui::Rect::from_min_size(icon.min, vec2(strip, icon.height())),
            Side::Right => egui::Rect::from_min_size(
                egui::pos2(icon.max.x - strip, icon.min.y),
                vec2(strip, icon.height()),
            ),
        };
        let ink = v.fg_stroke.color;
        if open {
            painter.rect_filled(strip_rect.shrink(1.0), CornerRadius::same(1), ink);
        }
        painter.rect_stroke(
            icon,
            CornerRadius::same(3),
            Stroke::new(1.5, ink),
            egui::StrokeKind::Inside,
        );
        let x = match side {
            Side::Left => strip_rect.max.x,
            Side::Right => strip_rect.min.x,
        };
        painter.vline(x, icon.y_range(), Stroke::new(1.5, ink));
    }
    if response
        .on_hover_text(format!("{verb}{name}（{key}）"))
        .clicked()
    {
        toggle_panel(app, side, width);
    }
}

fn modal_open(app: &App) -> bool {
    let d = &app.dialogs;
    d.save_as.is_some() || d.import.is_some() || d.share.is_some() || d.about
}

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let fill = if enabled { SAFETY } else { GRID };
    let button = egui::Button::new(RichText::new(text).font(theme::bold(14.0)).color(GRAPHITE))
        .fill(fill)
        .stroke(Stroke::new(1.0, if enabled { SAFETY_DEEP } else { GRID }))
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(0.0, 30.0));
    ui.add_enabled(enabled, button)
}

const COMPACT_WIDTH: f32 = 720.0;

pub fn is_compact(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < COMPACT_WIDTH
}

fn site_picker(app: &mut App, ui: &mut Ui, width: f32) {
    let current = app.site.id;
    let demolishing = app.mode == Mode::Demolish;
    let stars_of = |id: SiteId| {
        if demolishing {
            crate::demolish::stars_at(app, id)
        } else {
            app.store.stars(id)
        }
    };
    let label = format!(
        "{} {}  {}",
        app.site.number,
        app.site.name,
        star_text(stars_of(current))
    );
    let mut chosen = None;
    let _ = egui::ComboBox::from_id_salt("site")
        .selected_text(label)
        .width(width)
        .show_ui(ui, |ui| {
            for id in SiteId::ALL {
                let s = id.site();
                let text = format!(
                    "{} {}  {}  · {} m",
                    s.number,
                    s.name,
                    star_text(stars_of(id)),
                    s.span as i64
                );
                if ui.selectable_label(id == current, text).clicked() {
                    chosen = Some(id);
                }
            }
        })
        .response
        .accessible_name("場地");
    if let Some(id) = chosen {
        app.switch_site(id);
    }
}

fn edit_buttons(app: &mut App, ui: &mut Ui) {
    ui.menu_button("檔案", |ui| file_menu(app, ui));
    ui.add_enabled_ui(app.mode == Mode::Design, |ui| {
        if ui
            .add_enabled(!app.undo.is_empty(), egui::Button::new("復原"))
            .on_hover_text("⌘Z")
            .clicked()
        {
            app.undo();
        }
        if ui
            .add_enabled(!app.redo.is_empty(), egui::Button::new("重做"))
            .on_hover_text("⇧⌘Z")
            .clicked()
        {
            app.redo();
        }
    });
}

fn mode_button(app: &mut App, ui: &mut Ui) {
    match app.mode {
        Mode::Design => {
            if primary_button(ui, "▶ 載重測試", true)
                .on_hover_text("讓卡車開過去（T）")
                .clicked()
            {
                app.start_test();
            }
            if ui
                .add(egui::Button::new("爆破").min_size(vec2(0.0, 30.0)))
                .on_hover_text("反過來玩：放炸藥把橋弄倒（D）")
                .clicked()
            {
                app.start_demolish(crate::demolish::Target::Level);
            }
        }
        Mode::Test => {
            if ui.button("← 回到設計").on_hover_text("Esc").clicked() {
                app.leave_test();
            }
        }
        Mode::Demolish => {
            let armed = app.demolition.as_ref().is_some_and(|d| d.armed());
            if primary_button(ui, "引爆", armed)
                .on_hover_text("切斷放了炸藥的桿件")
                .clicked()
            {
                app.detonate();
            }
            if ui.button("← 回到設計").on_hover_text("Esc").clicked() {
                app.leave_test();
            }
        }
    }
}

fn star_readout(app: &App, ui: &mut Ui) {
    if app.mode == Mode::Demolish {
        if app
            .demolition
            .as_ref()
            .is_some_and(|d| d.target == crate::demolish::Target::Level)
        {
            let stars = crate::demolish::stars_at(app, app.site.id);
            ui.label(
                RichText::new(star_text(stars))
                    .font(theme::body(16.0))
                    .color(if stars > 0 { SAFETY_DEEP } else { MUTED }),
            )
            .on_hover_text("爆破關卡的最佳成績");
        }
        return;
    }
    let stars = app.site.stars(app.cost.total, app.analysis.passed());
    ui.label(
        RichText::new(star_text(stars))
            .font(theme::body(16.0))
            .color(if stars > 0 { SAFETY_DEEP } else { MUTED }),
    )
    .on_hover_text(format!(
        "★ 通過載重測試\n★★ 造價 ≤ {}\n★★★ 造價 ≤ {}",
        money(app.site.reference_cost),
        money(app.site.challenge_cost)
    ));
}

fn top_bar(app: &mut App, ui: &mut Ui) {
    if is_compact(ui) {
        top_bar_compact(app, ui);
        return;
    }
    ui.horizontal(|ui| {
        panel_toggle(app, ui, Side::Left);
        ui.label(RichText::new("臨界").font(theme::bold(19.0)));
        ui.label(
            RichText::new("CRITICAL")
                .font(theme::mono_bold(11.0))
                .color(MUTED),
        );
        ui.add_space(14.0);
        ui.separator();
        site_picker(app, ui, 170.0);
        edit_buttons(app, ui);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            panel_toggle(app, ui, Side::Right);
            ui.add_space(6.0);
            mode_button(app, ui);
            ui.add_space(10.0);
            star_readout(app, ui);
            if app.mode != Mode::Demolish {
                ui.label(RichText::new(money(app.cost.total)).font(theme::mono_bold(17.0)));
                ui.label(RichText::new("造價").color(MUTED));
            }
        });
    });
}

fn top_bar_compact(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        panel_toggle(app, ui, Side::Left);
        ui.label(RichText::new("臨界").font(theme::bold(19.0)));
        site_picker(app, ui, 104.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            panel_toggle(app, ui, Side::Right);
            star_readout(app, ui);
        });
    });
    ui.horizontal(|ui| {
        edit_buttons(app, ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            mode_button(app, ui);
            if app.mode == Mode::Test {
                ui.label(RichText::new(money(app.cost.total)).font(theme::mono_bold(15.0)));
            }
        });
    });
}

fn file_menu(app: &mut App, ui: &mut Ui) {
    ui.set_min_width(200.0);
    if ui.button("清除這個場地的設計").clicked() {
        app.leave_test();
        app.clear_design();
        ui.close();
    }
    ui.separator();
    if ui.button("另存新檔…").clicked() {
        app.dialogs.save_as = Some(String::new());
        app.dialogs.save_error = None;
        ui.close();
    }
    let saves: Vec<(usize, String, String)> = app
        .store
        .saves
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let site = SiteId::from_key(&s.site).map_or("?", |id| id.site().name);
            (i, s.name.clone(), site.to_string())
        })
        .collect();
    if saves.is_empty() {
        ui.label(RichText::new("還沒有存檔").color(MUTED));
    } else {
        ui.label(
            RichText::new("開啟存檔")
                .font(theme::body(12.0))
                .color(MUTED),
        );
        for (i, name, site) in saves {
            ui.horizontal(|ui| {
                if ui.button(format!("{name}  ·  {site}")).clicked() {
                    if let Some(d) = app.store.saves[i].design() {
                        app.leave_test();
                        app.load_design(d);
                        app.toast(format!("已開啟「{name}」"), ToastKind::Info);
                    }
                    ui.close();
                }
                let confirm = app.dialogs.confirm_delete_save == Some(i);
                let label = if confirm { "確定刪除" } else { "✕" };
                let b = egui::Button::new(RichText::new(label).color(COMPRESSION)).frame(confirm);
                if ui
                    .add(b)
                    .on_hover_text("刪除這個存檔（再按一次確定）")
                    .clicked()
                {
                    if confirm {
                        app.store.saves.remove(i);
                        app.dialogs.confirm_delete_save = None;
                        app.dirty_store = true;
                    } else {
                        app.dialogs.confirm_delete_save = Some(i);
                    }
                }
            });
        }
    }
    ui.separator();
    if ui.button("複製分享連結").clicked() {
        let url = app.share_url();
        ui.ctx().copy_text(url.clone());
        app.dialogs.share = Some((Shared::Link, url));
        ui.close();
    }
    if ui.button("複製設計代碼（JSON）").clicked() {
        let code = critical_core::share::to_json(&app.design);
        ui.ctx().copy_text(code.clone());
        app.dialogs.share = Some((Shared::Code, code));
        ui.close();
    }
    if ui.button("匯入分享連結或代碼…").clicked() {
        app.dialogs.import = Some(String::new());
        app.dialogs.import_error = None;
        ui.close();
    }
    ui.separator();
    if ui.button("關於臨界").clicked() {
        app.dialogs.about = true;
        ui.close();
    }
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text)
            .font(theme::bold(13.0))
            .color(GRAPHITE_SOFT),
    );
}

fn tools(app: &mut App, ui: &mut Ui) {
    if app.mode == Mode::Demolish {
        return crate::demolish::tools(app, ui);
    }
    let design = app.mode == Mode::Design;
    ui.add_enabled_ui(design, |ui| {
        section_title(ui, "工具");
        egui::Grid::new("tools")
            .num_columns(2)
            .spacing(vec2(6.0, 6.0))
            .show(ui, |ui| {
                for (i, tool) in Tool::ALL.into_iter().enumerate() {
                    let selected = app.tool == tool;
                    let text = RichText::new(format!("{}  {}", tool.name(), key_name(tool.key())));
                    let b = egui::Button::selectable(selected, text).min_size(vec2(84.0, 30.0));
                    if ui.add(b).on_hover_text(tool.hint()).clicked() {
                        app.tool = tool;
                        app.pending = None;
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 6.0;
            ui.label(RichText::new("格線").color(MUTED));
            for g in [0.25, 0.5, 1.0] {
                ui.selectable_value(&mut app.grid, g, format!("{g} m"));
            }
        });

        ui.add_space(10.0);
        ui.separator();
        let n = app.selection.members.len();
        let title = if n > 0 {
            format!("選取的 {n} 根桿件")
        } else {
            "新畫的桿件".to_string()
        };
        section_title(ui, &title);
        let mut stock = app.stock;
        for m in MaterialId::ALL {
            let p = m.props();
            let text = RichText::new(format!("{}  {} MPa", p.name, (p.fy / 1000.0) as i64));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 2.0, crate::canvas::material_color(m));
                ui.radio_value(&mut stock.material, m, text)
                    .on_hover_text(format!(
                        "{} · 每公斤 ${} / ${}（棒／管）",
                        p.grade, p.price_bar, p.price_tube
                    ));
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for s in Shape::ALL {
                ui.selectable_value(&mut stock.section.shape, s, s.name());
            }
        });
        ui.add_space(4.0);
        let mut idx = stock.section.size_index();
        ui.horizontal(|ui| {
            let step = |t| {
                egui::Button::new(RichText::new(t).font(theme::mono_bold(15.0)))
                    .min_size(vec2(32.0, 32.0))
            };
            if ui.add(step("−")).on_hover_text("[").clicked() && idx > 0 {
                idx -= 1;
            }
            ui.label(RichText::new(format!("{} mm", SIZES_MM[idx])).font(theme::mono_bold(15.0)));
            if ui.add(step("+")).on_hover_text("]").clicked() && idx + 1 < SIZES_MM.len() {
                idx += 1;
            }
        });
        let slider = egui::Slider::new(&mut idx, 0..=SIZES_MM.len() - 1).show_value(false);
        let _ = ui
            .add_sized(vec2(ui.available_width(), 20.0), slider)
            .accessible_name("斷面尺寸");
        stock.section = Section::new(stock.section.shape, SIZES_MM[idx]).unwrap_or(stock.section);
        let sec = stock.section;
        ui.label(
            RichText::new(format!(
                "A {:.1} cm²   r {:.1} mm\n每公尺 {:.1} kg",
                sec.area() * 1e4,
                sec.radius() * 1e3,
                stock.mass(1.0)
            ))
            .font(theme::mono(11.5))
            .color(GRAPHITE_SOFT),
        );
        if stock != app.stock {
            app.apply_stock(stock);
        }
    });

    ui.add_space(10.0);
    ui.separator();
    section_title(ui, "顯示");
    if design {
        ui.checkbox(&mut app.show_ratios, "用顏色顯示應力比")
            .on_hover_text("藍＝拉、紅＝壓，越深越接近容許值；✕ 是超載");
        if ui
            .checkbox(&mut app.show_mechanism, "不穩定時播放垮掉的樣子")
            .changed()
        {
            app.mechanism_since = app.now;
        }
    } else if let Some(t) = &mut app.test {
        ui.checkbox(&mut t.show_values, "顯示桿件內力與支承反力");
    }
    ui.add_space(8.0);
    legend(ui);
}

fn legend(ui: &mut Ui) {
    let row = |ui: &mut Ui, color: Color32, text: &str| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(22.0, 10.0), egui::Sense::hover());
            ui.painter().line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(5.0, color),
            );
            ui.label(
                RichText::new(text)
                    .font(theme::body(12.0))
                    .color(GRAPHITE_SOFT),
            );
        });
    };
    row(ui, TENSION, "拉力（＋）");
    row(ui, COMPRESSION, "壓力（−）");
    ui.label(
        RichText::new("線越粗受力越大")
            .font(theme::body(11.5))
            .color(MUTED),
    );
}

fn key_name(k: Key) -> &'static str {
    match k {
        Key::V => "V",
        Key::J => "J",
        Key::M => "M",
        Key::E => "E",
        _ => "",
    }
}

fn kv(ui: &mut Ui, key: &str, value: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).color(GRAPHITE_SOFT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).font(theme::mono(12.5)));
        });
    });
}

fn inspector(app: &mut App, ui: &mut Ui) {
    if app.mode == Mode::Demolish {
        return crate::demolish::inspector(app, ui);
    }
    if let Some(m) = app.selection.single_member() {
        member_details(app, ui, m);
    } else if let Some(j) = app.selection.single_joint() {
        joint_details(app, ui, j);
    } else if !app.selection.is_empty() {
        section_title(ui, "選取");
        ui.label(format!(
            "{} 根桿件、{} 個節點",
            app.selection.members.len(),
            app.selection.joints.len()
        ));
        ui.label(RichText::new("左邊改材料或斷面會套用到全部選取的桿件").color(MUTED));
        ui.add_space(10.0);
        summary(app, ui);
    } else {
        summary(app, ui);
    }
}

fn summary(app: &mut App, ui: &mut Ui) {
    section_title(ui, &format!("場地 {} · {}", app.site.number, app.site.name));
    ui.label(RichText::new(app.site.blurb).color(GRAPHITE_SOFT));
    ui.add_space(10.0);

    section_title(ui, "造價");
    let c = app.cost;
    ui.label(RichText::new(money(c.total)).font(theme::mono_bold(24.0)));
    kv(ui, &format!("鋼材 {:.0} kg", c.steel_kg), money(c.material));
    kv(
        ui,
        &format!("接頭 {} 個 × 2 片", c.joint_count),
        money(c.connections),
    );
    kv(
        ui,
        &format!("品項 {} 種", c.product_count),
        money(c.products),
    );
    kv(ui, "場地與基礎", money(c.site));
    ui.add_space(6.0);
    let best = app.store.best_cost.get(app.site.id.key()).copied();
    egui::Frame::new()
        .fill(PAPER)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            kv(ui, "★★ 門檻", money(app.site.reference_cost));
            kv(ui, "★★★ 門檻", money(app.site.challenge_cost));
            kv(ui, "你的最佳", best.map_or("—".into(), money));
        });

    ui.add_space(10.0);
    section_title(ui, "結構檢查");
    let a = &app.analysis;
    match &a.stability {
        Stability::Unstable { loose, .. } => {
            ui.label(
                RichText::new("▲ 不穩定")
                    .font(theme::bold(14.0))
                    .color(COMPRESSION),
            );
            let text = if app.design.members.is_empty() {
                "還沒有桿件。從一端的橋台開始，用三角形把橋面節點撐起來。".to_string()
            } else {
                format!(
                    "有 {} 個節點可以自由移動（畫布上的紅色虛線）。每一格都要是三角形，或加一根斜桿。桿件數＋支承反力數至少要等於節點數 × 2。",
                    loose.len()
                )
            };
            ui.label(RichText::new(text).color(GRAPHITE_SOFT));
        }
        Stability::Stable => {
            if a.passed() {
                ui.label(
                    RichText::new("✓ 撐得住")
                        .font(theme::bold(14.0))
                        .color(PASS),
                );
            } else {
                let failing = a.members.iter().filter(|r| r.ratio > 1.0).count();
                ui.label(
                    RichText::new(format!("✕ {failing} 根桿件會超載"))
                        .font(theme::bold(14.0))
                        .color(COMPRESSION),
                );
            }
            kv(ui, "最大應力比", format!("{:.2}", a.max_ratio));
            if let Some(w) = a.worst_member
                && ui.link(format!("看最吃力的桿件 #{}", w + 1)).clicked()
            {
                app.selection.clear();
                app.selection.members.insert(w);
                crate::canvas::sync_stock(app);
            }
        }
    }
}

fn member_details(app: &mut App, ui: &mut Ui, m: usize) {
    let (design, analysis) = match &app.test {
        Some(t) => (&t.design, &t.analysis),
        None => (&app.design, &app.analysis),
    };
    let Some(member) = design.members.get(m) else {
        return;
    };
    let stock = member.stock;
    let r = analysis.members[m];
    let len = r.length;
    section_title(ui, &format!("桿件 #{}", m + 1));
    ui.label(RichText::new(stock.label() + " mm").font(theme::bold(15.0)));
    ui.add_space(4.0);
    let sec = stock.section;
    kv(ui, "長度 L", format!("{len:.2} m"));
    kv(ui, "斷面積 A", format!("{:.1} cm²", sec.area() * 1e4));
    kv(ui, "迴轉半徑 r", format!("{:.1} mm", sec.radius() * 1e3));
    kv(ui, "細長比 L/r", format!("{:.0}", len / sec.radius()));
    kv(ui, "容許拉力 φTn", format!("{:.0} kN", r.tension_capacity));
    kv(
        ui,
        "容許壓力 φPn",
        format!("{:.0} kN", r.compression_capacity),
    );
    kv(ui, "容許彎矩 φMn", format!("{:.0} kN·m", r.moment_capacity));

    ui.add_space(8.0);
    if !analysis.is_stable() {
        ui.label(RichText::new("結構不穩定，還沒有內力可以看").color(COMPRESSION));
        return;
    }
    kv(ui, "最大拉力", format!("{:.0} kN", r.max_tension));
    kv(ui, "最大壓力", format!("{:.0} kN", r.max_compression));
    kv(ui, "最大彎矩", format!("{:.1} kN·m", r.max_moment));
    let (icon, color) = if r.ratio > 1.0 {
        ("✕ 超載", COMPRESSION)
    } else {
        ("✓ 安全", PASS)
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("應力比").color(GRAPHITE_SOFT));
        ui.label(RichText::new(format!("{:.2}", r.ratio)).font(theme::mono_bold(20.0)));
        ui.label(RichText::new(icon).font(theme::bold(13.0)).color(color));
    });
    let tension_governs =
        r.max_tension / r.tension_capacity >= r.max_compression / r.compression_capacity;
    let bending_governs = r.max_moment / r.moment_capacity
        >= (r.max_tension / r.tension_capacity).max(r.max_compression / r.compression_capacity);
    let why = if r.ratio <= 1.0 {
        if r.ratio < 0.4 {
            "還有很多餘裕，可以試試更小的斷面省錢。"
        } else {
            "受力在容許範圍內。"
        }
    } else if bending_governs {
        "彎矩太大：節點是剛接的，桿件會跟著彎。加大斷面，或加斜桿讓力改走軸向。"
    } else if tension_governs {
        "拉力超過容許值：加大斷面或改用更強的鋼。"
    } else if stock.slenderness_lambda(len) > 2.25 {
        "壓力下會挫屈：桿件太細長。加大斷面（方管的 r 比較大）或把它縮短。"
    } else {
        "壓力超過容許值：加大斷面或改用更強的鋼。"
    };
    ui.label(RichText::new(why).color(GRAPHITE_SOFT));

    ui.add_space(12.0);
    section_title(ui, "挫屈曲線");
    ui.label(
        RichText::new("同一個斷面，桿件越長能承受的壓力越小")
            .font(theme::body(11.5))
            .color(MUTED),
    );
    let x_max = (len * 2.0).max(8.0);
    let curve: Vec<(f64, f64)> = (1..=80)
        .map(|i| {
            let l = x_max * i as f64 / 80.0;
            (l, stock.compression_capacity(l))
        })
        .collect();
    let y_max = curve[0].1.max(r.max_compression) * 1.1;
    let (f, resp) = charts::frame(
        ui,
        150.0,
        Axis {
            min: 0.0,
            max: x_max,
        },
        Axis {
            min: 0.0,
            max: y_max,
        },
        "桿長 m",
        "容許壓力 kN",
    );
    charts::line(ui, &f, &curve, COMPRESSION);
    if r.max_compression > 0.0 {
        charts::hline(
            ui,
            &f,
            r.max_compression,
            GRAPHITE_SOFT,
            &format!("需求 {:.0} kN", r.max_compression),
        );
    }
    charts::marker(
        ui,
        &f,
        len,
        r.compression_capacity,
        GRAPHITE,
        Some(&format!("{:.2} m", len)),
    );
    charts::hover(ui, &f, &resp, |l| {
        Some((
            stock.compression_capacity(l),
            format!("L {l:.1} m  φPn {:.0} kN", stock.compression_capacity(l)),
        ))
    });

    ui.add_space(12.0);
    section_title(ui, "影響線");
    ui.label(
        RichText::new("卡車開到每個位置時，這根桿件受多少力")
            .font(theme::body(11.5))
            .color(MUTED),
    );
    let pts: Vec<(f64, f64)> = analysis
        .positions
        .iter()
        .enumerate()
        .step_by(2)
        .map(|(i, &x)| (x, analysis.force(m, i)))
        .collect();
    let lo = pts.iter().map(|p| p.1).fold(0.0, f64::min);
    let hi = pts.iter().map(|p| p.1).fold(0.0, f64::max);
    let pad = (hi - lo).max(1.0) * 0.15;
    let show_t = r.tension_capacity <= hi + (hi - lo) * 0.6;
    let show_c = -r.compression_capacity >= lo - (hi - lo) * 0.6;
    let y = Axis {
        min: (lo - pad).min(if show_c {
            -r.compression_capacity * 1.15
        } else {
            0.0
        }),
        max: (hi + pad).max(if show_t {
            r.tension_capacity * 1.15
        } else {
            0.0
        }),
    };
    let end = analysis.positions.last().copied().unwrap_or(1.0);
    let (f, resp) = charts::frame(
        ui,
        150.0,
        Axis { min: 0.0, max: end },
        y,
        "卡車車頭位置 m",
        "軸力 kN",
    );
    charts::signed_line(ui, &f, &pts);
    if show_t {
        charts::hline(ui, &f, r.tension_capacity, TENSION, "容許拉力");
    }
    if show_c {
        charts::hline(ui, &f, -r.compression_capacity, COMPRESSION, "容許壓力");
    }
    let crit = r.critical_position;
    let n = analysis.force(m, crit);
    charts::marker(
        ui,
        &f,
        analysis.positions[crit],
        n,
        GRAPHITE,
        Some(&format!("{n:+.0}")),
    );
    if let Some(t) = &app.test
        && t.collapse.is_none()
    {
        charts::vline(ui, &f, t.front, SAFETY);
    }
    let a2 = analysis.clone();
    charts::hover(ui, &f, &resp, move |x| {
        let n = a2.force_at(m, x);
        Some((n, format!("{x:.1} m  {n:+.0} kN")))
    });
}

fn joint_details(app: &mut App, ui: &mut Ui, j: usize) {
    let p = app.design.joints[j];
    let kind = app.site.fixed.get(j).map(|f| f.kind);
    let title = match kind {
        Some(FixedKind::Deck) => "橋面節點",
        Some(FixedKind::Abutment) => "橋台支承",
        Some(FixedKind::Pier) => "橋墩支承",
        Some(FixedKind::ArchAbutment) => "拱座",
        Some(FixedKind::Anchorage) => "錨點",
        None => "節點",
    };
    section_title(ui, title);
    kv(ui, "x", format!("{:.2} m", p.x));
    kv(ui, "y", format!("{:+.2} m", p.y));
    kv(ui, "連接的桿件", format!("{}", app.design.joint_degree(j)));
    if kind.is_some() {
        ui.label(RichText::new("固定節點，不能移動或刪除").color(MUTED));
    } else {
        ui.label(RichText::new("方向鍵可以一格一格移動").color(MUTED));
    }
    if let Some(s) = app.site.fixed.get(j).and_then(|f| f.support) {
        let front = app.test.as_ref().map(|t| t.front);
        let reactions = app
            .analysis
            .reactions_at(&app.site, front.unwrap_or(-100.0));
        if let Some((_, r)) = reactions.iter().find(|(k, _)| *k == j) {
            ui.add_space(6.0);
            let label = if front.is_some() {
                "目前反力"
            } else {
                "靜載反力"
            };
            section_title(ui, label);
            kv(ui, "垂直", format!("{:.0} kN", r.y));
            if s == critical_core::Support::Pin {
                kv(ui, "水平", format!("{:.0} kN", r.x));
            }
        }
    }
}

fn status_bar(app: &mut App, ui: &mut Ui) {
    if is_compact(ui) {
        ui.horizontal(|ui| {
            status_verdict(app, ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(money(app.cost.total)).font(theme::mono_bold(15.0)));
                ui.label(RichText::new("造價").color(MUTED));
            });
        });
        ui.horizontal(|ui| status_counts(app, ui));
        return;
    }
    ui.horizontal(|ui| {
        status_verdict(app, ui);
        ui.separator();
        status_counts(app, ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(app.tool.hint()).color(MUTED));
        });
    });
}

fn status_verdict(app: &App, ui: &mut Ui) {
    let a = &app.analysis;
    match &a.stability {
        Stability::Unstable { .. } => {
            ui.label(RichText::new("▲ 結構不穩定").color(COMPRESSION));
        }
        Stability::Stable if a.passed() => {
            ui.label(RichText::new("✓ 結構穩定，撐得住").color(PASS));
        }
        Stability::Stable => {
            ui.label(RichText::new("✕ 結構穩定，但有桿件超載").color(COMPRESSION));
        }
    }
}

fn status_counts(app: &App, ui: &mut Ui) {
    let a = &app.analysis;
    ui.label(RichText::new(format!("桿件 {}", app.design.members.len())).font(theme::mono(12.0)));
    ui.label(RichText::new(format!("節點 {}", app.design.joints.len())).font(theme::mono(12.0)));
    if a.is_stable() {
        ui.label(RichText::new(format!("最大應力比 {:.2}", a.max_ratio)).font(theme::mono(12.0)));
    }
}

fn test_bar(app: &mut App, ui: &mut Ui) {
    let Some(t) = &app.test else { return };
    let (playing, finished, collapsing) = (t.playing, t.finished, t.collapse.is_some());
    let end = t.end();
    let limit = t.stop_at.unwrap_or(end);
    let mut front = t.front;
    let mut speed = t.speed;
    let mut ex = t.exaggeration;
    let auto = t.auto_exaggeration;
    let mut toggle = false;
    let mut restart = false;
    if is_compact(ui) {
        ui.horizontal(|ui| {
            play_buttons(ui, playing, finished, collapsing, &mut toggle, &mut restart);
            speed_chips(ui, &mut speed);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("卡車").color(MUTED));
            let width = (ui.available_width() - 90.0).max(60.0);
            truck_slider(ui, &mut front, limit, collapsing, width);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("變形放大").color(MUTED));
            let width = (ui.available_width() - 90.0).max(60.0);
            exaggeration_slider(ui, &mut ex, auto, width);
        });
    } else {
        ui.horizontal(|ui| {
            play_buttons(ui, playing, finished, collapsing, &mut toggle, &mut restart);
            ui.separator();
            ui.label(RichText::new("卡車").color(MUTED));
            let width = (ui.available_width() - 420.0).max(120.0);
            truck_slider(ui, &mut front, limit, collapsing, width);
            ui.separator();
            speed_chips(ui, &mut speed);
            ui.separator();
            ui.label(RichText::new("變形放大").color(MUTED));
            exaggeration_slider(ui, &mut ex, auto, 80.0);
        });
    }
    if restart {
        app.restart_test();
        return;
    }
    if let Some(t) = &mut app.test {
        if toggle {
            t.playing = !t.playing;
        }
        t.speed = speed;
        t.exaggeration = ex;
    }
    if (front - t_front(app)).abs() > 1e-9 {
        app.scrub(front);
    }
}

fn play_buttons(
    ui: &mut Ui,
    playing: bool,
    finished: bool,
    collapsing: bool,
    toggle: &mut bool,
    restart: &mut bool,
) {
    let label = if playing { "‖暫停" } else { "▶ 播放" };
    if ui
        .add_enabled(
            !finished && !collapsing,
            egui::Button::new(label).min_size(vec2(76.0, 28.0)),
        )
        .on_hover_text("空白鍵")
        .clicked()
    {
        *toggle = true;
    }
    if ui.button("重來").on_hover_text("R").clicked() {
        *restart = true;
    }
}

fn truck_slider(ui: &mut Ui, front: &mut f64, limit: f64, collapsing: bool, width: f32) {
    ui.add_enabled_ui(!collapsing, |ui| {
        ui.spacing_mut().slider_width = width;
        let _ = ui
            .add(egui::Slider::new(front, 0.0..=limit.max(0.01)).show_value(false))
            .accessible_name("卡車位置");
    });
    ui.label(RichText::new(format!("{:5.1} m", *front)).font(theme::mono(12.5)));
}

fn speed_chips(ui: &mut Ui, speed: &mut f64) {
    for s in [0.5, 1.0, 2.0] {
        ui.selectable_value(speed, s, format!("{s}×"));
    }
}

fn exaggeration_slider(ui: &mut Ui, ex: &mut f32, auto: f32, width: f32) {
    ui.spacing_mut().slider_width = width;
    let _ = ui
        .add(egui::Slider::new(ex, 0.0..=(auto * 3.0).max(1.0)).show_value(false))
        .accessible_name("變形放大");
    ui.label(RichText::new(format!("×{:.0}", *ex)).font(theme::mono(12.0)));
}

fn t_front(app: &App) -> f64 {
    app.test.as_ref().map_or(0.0, |t| t.front)
}

fn result_card(app: &mut App, ui: &mut Ui) {
    if app.mode == Mode::Demolish {
        return crate::demolish::result(app, ui);
    }
    let Some(t) = &app.test else { return };
    let outcome = t.collapse.as_ref().map(|c| c.outcome());
    let passed_done = t.finished && t.analysis.passed() && outcome.is_none();
    let collapse_done = matches!(outcome, Some(Outcome::Fell | Outcome::Survived));
    if !passed_done && !collapse_done {
        return;
    }
    let rect = ui.max_rect();
    let mut again = false;
    let mut back = false;
    egui::Area::new(egui::Id::unique("result"))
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
                    if passed_done {
                        let stars = app.site.stars(t.cost.total, true);
                        ui.label(
                            RichText::new("卡車安全通過")
                                .font(theme::bold(18.0))
                                .color(PASS),
                        );
                        ui.label(
                            RichText::new(star_text(stars))
                                .font(theme::body(24.0))
                                .color(SAFETY_DEEP),
                        );
                        ui.label(
                            RichText::new(format!("造價 {}", money(t.cost.total)))
                                .font(theme::mono_bold(15.0)),
                        );
                        let next = match stars {
                            1 => format!(
                                "壓到 {} 以下可以拿到兩顆星",
                                money(app.site.reference_cost)
                            ),
                            2 => format!(
                                "壓到 {} 以下可以拿到三顆星",
                                money(app.site.challenge_cost)
                            ),
                            _ => "滿分。換一個場地挑戰看看".to_string(),
                        };
                        ui.label(RichText::new(next).color(GRAPHITE_SOFT));
                    } else {
                        let failed = t.failed_members();
                        let on_deck = t.stop_at.is_some_and(|x| x > 0.0);
                        let head = if t.stop_at.is_none() {
                            "橋在自己的重量下垮了".to_string()
                        } else if !on_deck {
                            "卡車還沒上橋，橋就撐不住自己的重量".to_string()
                        } else {
                            format!("卡車開到 {:.1} m 時，橋垮了", t.front)
                        };
                        ui.label(
                            RichText::new(head)
                                .font(theme::bold(17.0))
                                .color(COMPRESSION),
                        );
                        let detail = if t.stop_at.is_none() {
                            "結構不穩定：回到設計看紅色虛線，補上斜桿。".to_string()
                        } else {
                            let names: Vec<String> = failed
                                .iter()
                                .take(4)
                                .map(|m| format!("#{}", m + 1))
                                .collect();
                            let extra = if outcome == Some(Outcome::Survived) {
                                "其他桿件撐住了，但測試仍然失敗。"
                            } else {
                                ""
                            };
                            format!(
                                "先失敗的桿件：{}。{extra}\n點桿件看它的挫屈曲線和影響線。",
                                names.join("、")
                            )
                        };
                        ui.label(RichText::new(detail).color(GRAPHITE_SOFT));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "回到設計", true).clicked() {
                            back = true;
                        }
                        if ui.button("再看一次").clicked() {
                            again = true;
                        }
                    });
                });
        });
    if back {
        let failed = app
            .test
            .as_ref()
            .map(|t| t.failed_members())
            .unwrap_or_default();
        app.leave_test();
        if !failed.is_empty() {
            app.selection.clear();
            app.selection.members.extend(failed);
            crate::canvas::sync_stock(app);
        }
    } else if again {
        app.restart_test();
    }
}

fn code_box(ui: &mut Ui, text: &mut String, name: &str, font: egui::TextStyle) {
    let v = ui.visuals().clone();
    let mut frame = egui::Frame::new()
        .fill(v.text_edit_bg_color())
        .stroke(v.widgets.inactive.bg_stroke)
        .corner_radius(v.widgets.inactive.corner_radius)
        .begin(ui);
    let edit = egui::ScrollArea::vertical()
        .max_height(160.0)
        .show(&mut frame.content_ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .font(font)
                    .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(6, 4))),
            )
            .accessible_name(name)
        })
        .inner;
    if edit.has_focus() {
        frame.frame.stroke = v.selection.stroke;
    } else if edit.hovered() {
        frame.frame.stroke = v.widgets.hovered.bg_stroke;
    }
    frame.end(ui);
}

fn dialogs(app: &mut App, ctx: &egui::Context) {
    if let Some(mut name) = app.dialogs.save_as.take() {
        let mut keep = true;
        egui::Modal::new(egui::Id::unique("save_as")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(RichText::new("另存新檔").font(theme::bold(16.0)));
            ui.label(RichText::new("同名的存檔會被覆蓋").color(MUTED));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .hint_text("例如：第一座 Warren")
                    .desired_width(f32::INFINITY),
            );
            edit.request_focus();
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if let Some(err) = &app.dialogs.save_error {
                ui.label(RichText::new(format!("✕ {err}")).color(COMPRESSION));
            }
            ui.horizontal(|ui| {
                let ok = !name.trim().is_empty();
                if (primary_button(ui, "儲存", ok).clicked() || enter) && ok {
                    let n = name.trim().to_string();
                    if app.store.save_as(&n, &app.design).is_ok() {
                        app.dirty_store = true;
                        app.dialogs.save_error = None;
                        app.toast(format!("已儲存「{n}」"), ToastKind::Info);
                        keep = false;
                    } else {
                        app.dialogs.save_error = Some(
                            "存檔空間滿了，沒有儲存。按取消，到「檔案」選單刪掉幾份不用的存檔再存一次。"
                                .to_string(),
                        );
                    }
                }
                if ui.button("取消").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        });
        if keep {
            app.dialogs.save_as = Some(name);
        }
    }

    if let Some(mut text) = app.dialogs.import.take() {
        let mut keep = true;
        egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("匯入分享連結或代碼").font(theme::bold(16.0)));
            ui.label(
                RichText::new("貼上別人給你的連結；會取代目前場地的設計，可以用復原找回。")
                    .color(MUTED),
            );
            code_box(ui, &mut text, "分享連結或代碼", egui::TextStyle::Body);
            if let Some(err) = &app.dialogs.import_error {
                ui.label(RichText::new(format!("✕ {err}")).color(COMPRESSION));
            }
            ui.horizontal(|ui| {
                let ok = !text.trim().is_empty();
                if primary_button(ui, "匯入", ok).clicked() && ok {
                    app.leave_test();
                    if app.import(text.trim()) {
                        keep = false;
                    }
                }
                if ui.button("取消").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        });
        if keep {
            app.dialogs.import = Some(text);
        }
    }

    if let Some((kind, text)) = app.dialogs.share.take() {
        let (title, body, name) = match kind {
            Shared::Link => (
                "分享連結已複製",
                "打開這個連結就會載入同一座橋。設計整個存在連結裡，不會上傳到任何伺服器。",
                "分享連結",
            ),
            Shared::Code => (
                "設計代碼已複製",
                "這段 JSON 就是整座橋。貼到「匯入分享連結或代碼」就能載入，也可以存成文字檔自己保管。",
                "設計代碼",
            ),
        };
        let mut keep = true;
        egui::Modal::new(egui::Id::unique("share")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(title).font(theme::bold(16.0)));
            ui.label(RichText::new(body).color(MUTED));
            let mut shown = text.clone();
            code_box(ui, &mut shown, name, egui::TextStyle::Monospace);
            ui.horizontal(|ui| {
                if ui.button("再複製一次").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                if primary_button(ui, "完成", true).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    keep = false;
                }
            });
        });
        if keep {
            app.dialogs.share = Some((kind, text));
        }
    }

    if app.dialogs.about {
        egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("臨界 Critical").font(theme::bold(17.0)));
            ui.label(format!("版本 {}", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.label(RichText::new(
                "2D 桁架橋設計與載重測試。桿件強度與挫屈採 AASHTO LRFD 公式（拉力 φ=0.95、壓力 φ=0.90），載重為 HL-93 設計卡車加 33% 衝擊。造價是遊戲用的數字。",
            ).color(GRAPHITE_SOFT));
            ui.add_space(6.0);
            ui.label(RichText::new("字型：Noto Sans TC、JetBrains Mono（SIL Open Font License）").font(theme::body(12.0)).color(MUTED));
            if primary_button(ui, "關閉", true).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                app.dialogs.about = false;
            }
        });
    }
}
