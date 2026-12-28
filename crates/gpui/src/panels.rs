use critical_core::palette::{self, Rgba};
use critical_core::readout::{self, Card, Score, Tone};
use critical_core::scene::{self, Painter};
use critical_core::session::{Mode, Shared, Side, Target, ToastKind, Tool};
use critical_core::text::{money, ratio_text, star_text};
use critical_core::view::{Bounds as CBounds, Px};
use critical_core::{MaterialId, SIZES_MM, Section, Shape, SiteId, Support, chart};
use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, ElementId, Entity, InteractiveElement,
    IntoElement, ListSizingBehavior, MouseButton, MouseMoveEvent, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, canvas, div, prelude::*, px,
    uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, Textarea};
use gpui_component::popover::Popover;
use gpui_component::radio::Radio;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::slider::{Slider, SliderState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable as _, Selectable as _, h_flex, v_flex};

use crate::bridge::{Bridge, INSPECTOR_WIDTH, TOOLS_WIDTH};
use crate::paint::{self, Fonts, from_bounds};
use crate::theme::{MONO, color};
use crate::ui::{
    Face, body, card, kv, muted, section_title, separator, small, soft, text, vseparator, well,
};

const MENU_REST: f32 = 340.0;
const SAVE_ROW: f32 = 32.0;

pub fn tone_color(t: Tone) -> Rgba {
    match t {
        Tone::Pass => palette::PASS,
        Tone::Fail => palette::COMPRESSION,
        Tone::Miss | Tone::Plain => palette::GRAPHITE,
    }
}

pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).primary().label(label).h(px(30.))
}

pub fn sync_slider(
    slider: &Entity<SliderState>,
    last_max: &mut f32,
    max: f32,
    value: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let current = slider.read(cx).value().start();
    let max_changed = (*last_max - max).abs() > 1e-4;
    if max_changed || (current - value).abs() > 1e-4 {
        *last_max = max;
        slider.update(cx, |st, cx| {
            if max_changed {
                st.set_max(max, window, cx);
            }
            st.set_value(value, window, cx);
        });
    }
}

pub fn on(
    weak: &WeakEntity<Bridge>,
    f: impl Fn(&mut Bridge, &mut Window, &mut Context<Bridge>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let weak = weak.clone();
    move |_, window, cx| {
        let _ = weak.update(cx, |b, cx| {
            f(b, window, cx);
            cx.notify();
        });
    }
}

fn bar() -> gpui::Div {
    h_flex()
        .w_full()
        .min_h(px(44.))
        .gap(px(8.))
        .px(px(12.))
        .py(px(7.))
        .bg(color(palette::PANEL))
        .border_color(color(palette::GRID))
}

fn menu_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .w_full()
        .h(px(30.))
        .px(px(10.))
        .rounded(px(4.))
        .text_size(px(14.))
        .cursor_pointer()
        .hover(|d| d.bg(color(palette::PAPER_DEEP)))
        .child(label.into())
}

pub fn space(h: f32) -> AnyElement {
    div().h(px(h)).flex_none().into_any_element()
}

fn tip(s: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let s: SharedString = s.into();
    move |window, cx| Tooltip::new(s.clone()).build(window, cx)
}

fn save_row(weak: &WeakEntity<Bridge>, i: usize, cx: &App) -> Option<AnyElement> {
    let bridge = weak.upgrade()?;
    let s = &bridge.read(cx).s;
    let save = s.store.saves.get(i)?;
    let site = SiteId::from_key(&save.site).map_or("?", |id| id.site().name);
    let armed = s.dialogs.confirm_delete_save == Some(i);
    let open = menu_item(("open-save", i), format!("{}  ·  {site}", save.name))
        .debug_selector(|| format!("open-save-{i}"))
        .flex_1()
        .on_click(on(weak, move |b, window, cx| {
            b.file_open = false;
            let save = &b.s.store.saves[i];
            let name = save.name.clone();
            if let Some(d) = save.design() {
                b.s.leave_test();
                b.s.load_design(d);
                b.s.toast(format!("已開啟「{name}」"), ToastKind::Info);
            }
            window.focus(&b.focus, cx);
        }));
    let delete = Button::new(("delete-save", i))
        .debug_selector(|| format!("delete-save-{i}"))
        .when(!armed, |b| b.ghost())
        .label(if armed { "確定刪除" } else { "✕" })
        .text_color(color(palette::COMPRESSION))
        .tooltip("刪除這個存檔（再按一次確定）")
        .on_click(on(weak, move |b, _, _| {
            if armed {
                b.s.store.saves.remove(i);
                b.s.dialogs.confirm_delete_save = None;
                b.s.dirty_store = true;
            } else {
                b.s.dialogs.confirm_delete_save = Some(i);
            }
        }));
    Some(
        h_flex()
            .w_full()
            .pt(px(2.))
            .gap(px(4.))
            .child(open)
            .child(delete)
            .into_any_element(),
    )
}

impl Bridge {
    fn toggle_button(&self, side: Side, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = Self::window_width(window);
        let (open, name, key, id) = match side {
            Side::Left => (
                self.s.store.tools_open(width),
                "工具列",
                "1",
                "toggle-tools",
            ),
            Side::Right => (
                self.s.store.inspector_open(width),
                "檢視器",
                "2",
                "toggle-inspector",
            ),
        };
        let verb = if open { "收合" } else { "展開" };
        let ink = color(palette::GRAPHITE);
        let strip = div()
            .w(px(6.))
            .h_full()
            .border_color(ink)
            .when(open, |d| d.bg(ink))
            .when(side == Side::Left, |d| d.border_r(px(1.5)))
            .when(side == Side::Right, |d| d.border_l(px(1.5)));
        let icon = h_flex()
            .w(px(20.))
            .h(px(14.))
            .rounded(px(3.))
            .border(px(1.5))
            .border_color(ink)
            .overflow_hidden()
            .when(side == Side::Right, |d| d.justify_end())
            .child(strip);
        Button::new(id)
            .debug_selector(|| id.to_string())
            .child(icon)
            .w(px(40.))
            .h(px(32.))
            .tooltip(format!("{verb}{name}（{key}）"))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.s.toggle_panel(side, Self::window_width(window));
                cx.notify();
            }))
            .into_any_element()
    }

    fn site_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.s.site.id;
        let label = format!(
            "{} {}  {}",
            self.s.site.number,
            self.s.site.name,
            star_text(self.s.site_stars(current))
        );
        let rows: Vec<(SiteId, String)> = SiteId::ALL
            .into_iter()
            .map(|id| {
                let s = id.site();
                (
                    id,
                    format!(
                        "{} {}  {}  · {} m",
                        s.number,
                        s.name,
                        star_text(self.s.site_stars(id)),
                        s.span as i64
                    ),
                )
            })
            .collect();
        let weak = cx.entity().downgrade();
        let toggled = weak.clone();
        Popover::new("site-menu")
            .open(self.site_open)
            .on_open_change(move |open, window, cx| {
                let open = *open;
                let _ = toggled.update(cx, |b, cx| {
                    b.site_open = open;
                    if !open {
                        window.focus(&b.focus, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new("site")
                    .debug_selector(|| "site".into())
                    .label(label)
                    .w(px(170.))
                    .h(px(32.)),
            )
            .content(move |_, _, _| {
                v_flex()
                    .w(px(240.))
                    .gap(px(2.))
                    .children(rows.iter().enumerate().map(|(i, (id, row))| {
                        let id = *id;
                        menu_item(("site", i), row.clone())
                            .debug_selector(|| format!("site-{i}"))
                            .when(id == current, |d| d.bg(color(palette::SELECTION)))
                            .on_click(on(&weak, move |b, window, cx| {
                                b.site_open = false;
                                b.s.switch_site(id);
                                window.focus(&b.focus, cx);
                            }))
                    }))
            })
            .into_any_element()
    }

    fn file_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.s.store.saves.len();
        let scroll = self.saves_scroll.clone();
        let weak = cx.entity().downgrade();
        let toggled = weak.clone();
        Popover::new("file-menu")
            .open(self.file_open)
            .on_open_change(move |open, window, cx| {
                let open = *open;
                let _ = toggled.update(cx, |b, cx| {
                    b.file_open = open;
                    if !open {
                        b.s.dialogs.confirm_delete_save = None;
                        window.focus(&b.focus, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new("file")
                    .debug_selector(|| "file".into())
                    .label("檔案")
                    .h(px(32.)),
            )
            .content(move |_, window, _| {
                let item =
                    |id: &'static str,
                     label: &'static str,
                     f: fn(&mut Bridge, &mut Window, &mut Context<Bridge>)| {
                        menu_item(id, label)
                            .debug_selector(|| id.into())
                            .on_click(on(&weak, move |b, window, cx| {
                                b.file_open = false;
                                window.focus(&b.focus, cx);
                                f(b, window, cx);
                            }))
                    };
                let mut list = v_flex()
                    .w(px(260.))
                    .gap(px(2.))
                    .child(item("clear", "清除這個場地的設計", |b, _, _| {
                        b.s.leave_test();
                        b.s.clear_design();
                    }))
                    .child(separator().my(px(4.)))
                    .child(item("save-as", "另存新檔…", Bridge::open_save));
                if count == 0 {
                    list = list.child(muted("還沒有存檔").px(px(8.)).py(px(4.)));
                } else {
                    let bridge = weak.clone();
                    let room = window.viewport_size().height - px(MENU_REST);
                    let room = ((room / px(SAVE_ROW)).floor() - 0.5) * px(SAVE_ROW);
                    list = list
                        .child(text("開啟存檔", 12.0, Face::Body, palette::MUTED).px(px(8.)))
                        .child(
                            div()
                                .relative()
                                .mt(px(-2.))
                                .child(
                                    uniform_list("saves", count, move |range, _, cx| {
                                        range
                                            .filter_map(|i| save_row(&bridge, i, cx))
                                            .collect::<Vec<_>>()
                                    })
                                    .with_sizing_behavior(ListSizingBehavior::Infer)
                                    .track_scroll(&scroll)
                                    .w_full()
                                    .max_h(room),
                                )
                                .vertical_scrollbar(&scroll),
                        );
                }
                list.child(separator().my(px(4.)))
                    .child(item("share-link", "複製分享連結", Bridge::copy_link))
                    .child(item(
                        "share-code",
                        "複製設計代碼（JSON）",
                        Bridge::copy_code,
                    ))
                    .child(item("import", "匯入分享連結或代碼…", Bridge::open_import))
                    .child(separator().my(px(4.)))
                    .child(item("about", "關於臨界", |b, _, _| {
                        b.s.dialogs.about = true
                    }))
            })
            .into_any_element()
    }

    fn mode_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let back = |cx: &mut Context<Self>| {
            Button::new("back")
                .debug_selector(|| "back".into())
                .label("← 回到設計")
                .h(px(30.))
                .tooltip("Esc")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.s.leave_test();
                    cx.notify();
                }))
                .into_any_element()
        };
        match self.s.mode {
            Mode::Design => vec![
                primary("start-test", "▶ 載重測試")
                    .debug_selector(|| "start-test".into())
                    .tooltip("讓卡車開過去（T）")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.start_test();
                        cx.notify();
                    }))
                    .into_any_element(),
                Button::new("start-demolish")
                    .debug_selector(|| "start-demolish".into())
                    .label("爆破")
                    .h(px(30.))
                    .tooltip("反過來玩：放炸藥把橋弄倒（D）")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.start_demolish(Target::Level);
                        cx.notify();
                    }))
                    .into_any_element(),
            ],
            Mode::Test => vec![back(cx)],
            Mode::Demolish => {
                let armed = self.s.demolition.as_ref().is_some_and(|d| d.armed());
                vec![
                    primary("detonate", "引爆")
                        .debug_selector(|| "detonate".into())
                        .tooltip("切斷放了炸藥的桿件")
                        .disabled(!armed)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.s.detonate();
                            cx.notify();
                        }))
                        .into_any_element(),
                    back(cx),
                ]
            }
        }
    }

    fn star_readout(&self) -> Option<AnyElement> {
        let (stars, hint) = match self.s.mode {
            Mode::Demolish => {
                let level = self
                    .s
                    .demolition
                    .as_ref()
                    .is_some_and(|d| d.target == Target::Level);
                if !level {
                    return None;
                }
                (
                    self.s.demolition_stars(self.s.site.id),
                    "爆破關卡的最佳成績".to_string(),
                )
            }
            _ => (self.s.stars_now(), readout::star_hint(&self.s)),
        };
        let ink = if stars > 0 {
            palette::SAFETY_DEEP
        } else {
            palette::MUTED
        };
        Some(
            text(star_text(stars), 16.0, Face::Body, ink)
                .id("stars")
                .tooltip(tip(hint))
                .into_any_element(),
        )
    }

    pub fn top_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let design = self.s.mode == Mode::Design;
        let left = h_flex()
            .gap(px(8.))
            .child(self.toggle_button(Side::Left, window, cx))
            .child(text("臨界", 19.0, Face::Bold, palette::GRAPHITE))
            .child(text("CRITICAL", 11.0, Face::MonoBold, palette::MUTED))
            .child(div().w(px(6.)))
            .child(vseparator())
            .child(self.site_picker(cx))
            .child(self.file_menu(cx))
            .child(
                Button::new("undo")
                    .debug_selector(|| "undo".into())
                    .label("復原")
                    .h(px(32.))
                    .tooltip("⌘Z")
                    .disabled(!design || self.s.undo.is_empty())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.undo();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("redo")
                    .debug_selector(|| "redo".into())
                    .label("重做")
                    .h(px(32.))
                    .tooltip("⇧⌘Z")
                    .disabled(!design || self.s.redo.is_empty())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.redo();
                        cx.notify();
                    })),
            );
        let mut right = h_flex().gap(px(8.));
        if self.s.mode != Mode::Demolish {
            right = right.child(muted("造價")).child(text(
                money(self.s.cost.total),
                17.0,
                Face::MonoBold,
                palette::GRAPHITE,
            ));
        }
        right = right
            .children(self.star_readout())
            .child(div().w(px(2.)))
            .children(self.mode_buttons(cx).into_iter().rev())
            .child(div().w(px(6.)))
            .child(self.toggle_button(Side::Right, window, cx));
        bar()
            .border_b_1()
            .justify_between()
            .child(left)
            .child(right)
            .into_any_element()
    }

    fn apply_stock(&mut self, f: impl FnOnce(&mut critical_core::Stock)) {
        let mut stock = self.s.stock;
        f(&mut stock);
        if stock != self.s.stock {
            self.s.apply_stock(stock);
        }
    }

    pub fn set_size_index(&mut self, idx: usize) {
        let idx = idx.min(SIZES_MM.len() - 1);
        self.apply_stock(|st| {
            st.section = Section::new(st.section.shape, SIZES_MM[idx]).unwrap_or(st.section);
        });
    }

    pub fn tools_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = if self.s.mode == Mode::Demolish {
            self.demolition_tools(cx)
        } else {
            self.design_tools(window, cx)
        };
        side(div().id("tools").w(px(TOOLS_WIDTH)).border_r_1(), content)
    }

    fn design_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = self.s.mode == Mode::Design;
        let stock = self.s.stock;
        let mut out: Vec<AnyElement> = vec![section_title("工具").into_any_element()];
        for (row, pair) in Tool::ALL.chunks(2).enumerate() {
            let mut line = h_flex().gap(px(6.));
            for (col, &tool) in pair.iter().enumerate() {
                line = line.child(
                    Button::new(("tool", row * 2 + col))
                        .debug_selector(move || format!("tool-{}", row * 2 + col))
                        .label(format!("{}  {}", tool.name(), tool.shortcut()))
                        .selected(self.s.tool == tool)
                        .disabled(!design)
                        .flex_1()
                        .h(px(30.))
                        .tooltip(tool.hint())
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.s.tool = tool;
                            this.s.pending = None;
                            cx.notify();
                        })),
                );
            }
            out.push(line.into_any_element());
        }
        let mut grid = h_flex()
            .gap(px(4.))
            .pt(px(6.))
            .child(muted("格線").mr(px(2.)));
        for (i, g) in [0.25, 0.5, 1.0].into_iter().enumerate() {
            grid = grid.child(
                Button::new(("grid", i))
                    .debug_selector(|| format!("grid-{i}"))
                    .ghost()
                    .label(format!("{g} m"))
                    .selected(self.s.grid == g)
                    .disabled(!design)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.s.grid = g;
                        cx.notify();
                    })),
            );
        }
        out.push(grid.into_any_element());
        out.push(separator().into_any_element());
        let n = self.s.selection.members.len();
        out.push(
            section_title(if n > 0 {
                format!("選取的 {n} 根桿件")
            } else {
                "新畫的桿件".to_string()
            })
            .into_any_element(),
        );
        for (i, m) in MaterialId::ALL.into_iter().enumerate() {
            let p = m.props();
            out.push(
                h_flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .size(px(10.))
                            .flex_none()
                            .rounded(px(2.))
                            .bg(color(scene::material_color(m))),
                    )
                    .child(
                        Radio::new(("material", i))
                            .debug_selector(|| format!("material-{i}"))
                            .label(format!("{}  {} MPa", p.name, (p.fy / 1000.0) as i64))
                            .checked(stock.material == m)
                            .disabled(!design)
                            .tooltip(format!(
                                "{} · 每公斤 ${} / ${}（棒／管）",
                                p.grade, p.price_bar, p.price_tube
                            ))
                            .on_click(cx.listener(move |this, _: &bool, _, cx| {
                                this.apply_stock(|st| st.material = m);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        let mut shapes = h_flex().gap(px(4.)).pt(px(4.));
        for (i, sh) in Shape::ALL.into_iter().enumerate() {
            shapes = shapes.child(
                Button::new(("shape", i))
                    .debug_selector(|| format!("shape-{i}"))
                    .ghost()
                    .label(sh.name())
                    .selected(stock.section.shape == sh)
                    .disabled(!design)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.apply_stock(|st| {
                            st.section = Section::new(sh, st.section.size_mm).unwrap_or(st.section);
                        });
                        cx.notify();
                    })),
            );
        }
        out.push(shapes.into_any_element());
        let idx = stock.section.size_index();
        let step =
            |id: &'static str, label: &'static str, key: &'static str, ok: bool, to: usize| {
                Button::new(id)
                    .debug_selector(|| id.into())
                    .label(label)
                    .w(px(32.))
                    .h(px(32.))
                    .tooltip(key)
                    .disabled(!design || !ok)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.set_size_index(to);
                        cx.notify();
                    }))
            };
        let down = step("size-down", "−", "[", idx > 0, idx.saturating_sub(1));
        let up = step("size-up", "+", "]", idx + 1 < SIZES_MM.len(), idx + 1);
        out.push(
            h_flex()
                .gap(px(8.))
                .pt(px(4.))
                .child(down)
                .child(text(
                    format!("{} mm", SIZES_MM[idx]),
                    15.0,
                    Face::MonoBold,
                    palette::GRAPHITE,
                ))
                .child(up)
                .into_any_element(),
        );
        let mut max = self.slider_max[0];
        sync_slider(
            &self.size,
            &mut max,
            SIZES_MM.len() as f32 - 1.0,
            idx as f32,
            window,
            cx,
        );
        self.slider_max[0] = max;
        out.push(
            div()
                .py(px(4.))
                .debug_selector(|| "size-slider".into())
                .child(Slider::new(&self.size).disabled(!design))
                .into_any_element(),
        );
        let sec = stock.section;
        out.push(
            text(
                format!(
                    "A {:.1} cm²   r {:.1} mm\n每公尺 {:.1} kg",
                    sec.area() * 1e4,
                    sec.radius() * 1e3,
                    stock.mass(1.0)
                ),
                11.5,
                Face::Mono,
                palette::GRAPHITE_SOFT,
            )
            .into_any_element(),
        );
        out.push(separator().into_any_element());
        out.push(section_title("顯示").into_any_element());
        if design {
            out.push(
                Checkbox::new("show-ratios")
                    .debug_selector(|| "show-ratios".into())
                    .label("用顏色顯示應力比")
                    .checked(self.s.show_ratios)
                    .tooltip("藍＝拉、紅＝壓，越深越接近容許值；✕ 是超過容許值")
                    .on_click(cx.listener(|this, v: &bool, _, cx| {
                        this.s.show_ratios = *v;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            out.push(
                Checkbox::new("show-mechanism")
                    .label("不穩定時播放垮掉的樣子")
                    .checked(self.s.show_mechanism)
                    .on_click(cx.listener(|this, v: &bool, _, cx| {
                        this.s.show_mechanism = *v;
                        this.s.mechanism_since = this.s.now;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        } else if let Some(t) = &self.s.test {
            out.push(
                Checkbox::new("show-values")
                    .label("顯示桿件內力與支承反力")
                    .checked(t.show_values)
                    .on_click(cx.listener(|this, v: &bool, _, cx| {
                        if let Some(t) = &mut this.s.test {
                            t.show_values = *v;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out.push(legend().into_any_element());
        if self.s.mode == Mode::Test {
            out.push(
                text(readout::test_note(), 11.5, Face::Body, palette::MUTED).into_any_element(),
            );
        }
        out
    }

    pub fn inspector_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let content = if self.s.mode == Mode::Demolish {
            self.demolition_inspector()
        } else if let Some(m) = self.s.selection.single_member() {
            self.member_details(m, cx)
        } else if let Some(j) = self.s.selection.single_joint() {
            self.joint_details(j)
        } else if !self.s.selection.is_empty() {
            let mut v = vec![
                section_title("選取").into_any_element(),
                body(format!(
                    "{} 根桿件、{} 個節點",
                    self.s.selection.members.len(),
                    self.s.selection.joints.len()
                ))
                .into_any_element(),
                muted("左邊改材料或斷面會套用到全部選取的桿件").into_any_element(),
                space(10.0),
            ];
            v.extend(self.summary(cx));
            v
        } else {
            self.summary(cx)
        };
        side(
            div().id("inspector").w(px(INSPECTOR_WIDTH)).border_l_1(),
            content,
        )
    }

    fn summary(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = &self.s;
        let c = s.cost;
        let best = s.store.best_cost.get(s.site.id.key()).copied();
        let check = readout::structure_check(s);
        let mut out = vec![
            section_title(format!("場地 {} · {}", s.site.number, s.site.name)).into_any_element(),
            soft(s.site.blurb).into_any_element(),
            space(10.0),
            section_title("造價").into_any_element(),
            text(money(c.total), 24.0, Face::MonoBold, palette::GRAPHITE).into_any_element(),
            kv(
                format!("鋼材 {:.0} kg", c.steel_kg),
                money(c.material),
                true,
            )
            .into_any_element(),
            kv(
                format!("接頭 {} 個 × 2 片", c.joint_count),
                money(c.connections),
                true,
            )
            .into_any_element(),
            kv(
                format!("品項 {} 種", c.product_count),
                money(c.products),
                true,
            )
            .into_any_element(),
            kv("場地與基礎", money(c.site), true).into_any_element(),
            space(6.0),
            well([
                kv("★★ 門檻", money(s.site.reference_cost), true).into_any_element(),
                kv("★★★ 門檻", money(s.site.challenge_cost), true).into_any_element(),
                kv("你的最佳", best.map_or("—".into(), money), true).into_any_element(),
            ])
            .into_any_element(),
            space(10.0),
            section_title("結構檢查").into_any_element(),
            text(check.headline, 14.0, Face::Bold, tone_color(check.tone)).into_any_element(),
        ];
        if let Some(detail) = check.detail {
            out.push(soft(detail).into_any_element());
        }
        let a = &s.analysis;
        if a.is_stable() {
            out.push(kv("最大應力比", ratio_text(a.max_ratio), true).into_any_element());
            if let Some(w) = a.worst_member {
                out.push(
                    text(
                        format!("看最吃力的桿件 #{}", w + 1),
                        14.0,
                        Face::Body,
                        palette::LINK,
                    )
                    .id("worst")
                    .cursor_pointer()
                    .hover(|d| d.underline())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.s.select_members([w]);
                        cx.notify();
                    }))
                    .into_any_element(),
                );
            }
        }
        out
    }

    fn member_details(&self, m: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (design, analysis) = match &self.s.test {
            Some(t) => (&t.design, &t.analysis),
            None => (&self.s.design, &self.s.analysis),
        };
        let Some(member) = design.members.get(m) else {
            return Vec::new();
        };
        let stock = member.stock;
        let r = analysis.members[m];
        let len = r.length;
        let sec = stock.section;
        let mut out = vec![
            section_title(format!("桿件 #{}", m + 1)).into_any_element(),
            text(stock.label() + " mm", 15.0, Face::Bold, palette::GRAPHITE).into_any_element(),
            space(4.0),
            kv("長度 L", format!("{len:.2} m"), true).into_any_element(),
            kv("斷面積 A", format!("{:.1} cm²", sec.area() * 1e4), true).into_any_element(),
            kv("迴轉半徑 r", format!("{:.1} mm", sec.radius() * 1e3), true).into_any_element(),
            kv("細長比 L/r", format!("{:.0}", len / sec.radius()), true).into_any_element(),
            kv(
                "容許拉力 φTn",
                format!("{:.0} kN", r.tension_capacity),
                true,
            )
            .into_any_element(),
            kv(
                "容許壓力 φPn",
                format!("{:.0} kN", r.compression_capacity),
                true,
            )
            .into_any_element(),
            kv(
                "容許彎矩 φMn",
                format!("{:.0} kN·m", r.moment_capacity),
                true,
            )
            .into_any_element(),
            space(8.0),
        ];
        if !analysis.is_stable() {
            out.push(
                text(
                    "結構不穩定，還沒有內力可以看",
                    14.0,
                    Face::Body,
                    palette::COMPRESSION,
                )
                .into_any_element(),
            );
            return out;
        }
        out.push(kv("最大拉力", format!("{:.0} kN", r.max_tension), true).into_any_element());
        out.push(kv("最大壓力", format!("{:.0} kN", r.max_compression), true).into_any_element());
        out.push(kv("最大彎矩", format!("{:.1} kN·m", r.max_moment), true).into_any_element());
        let (icon, ink) = if r.ratio > 1.0 {
            ("✕ 超過容許值", palette::COMPRESSION)
        } else {
            ("✓ 安全", palette::PASS)
        };
        out.push(
            h_flex()
                .gap(px(8.))
                .child(soft("應力比"))
                .child(text(
                    ratio_text(r.ratio),
                    20.0,
                    Face::MonoBold,
                    palette::GRAPHITE,
                ))
                .child(text(icon, 13.0, Face::Bold, ink))
                .into_any_element(),
        );
        out.push(soft(readout::member_advice(&r, stock)).into_any_element());
        out.push(space(12.0));
        out.push(section_title("挫屈曲線").into_any_element());
        out.push(small("同一個斷面，桿件越長能承受的壓力越小", palette::MUTED).into_any_element());
        out.push(self.chart_box(0, cx));
        out.push(space(12.0));
        out.push(section_title("影響線").into_any_element());
        out.push(small("卡車開到每個位置時，這根桿件受多少力", palette::MUTED).into_any_element());
        out.push(self.chart_box(1, cx));
        out
    }

    fn chart_box(&self, which: usize, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        div()
            .id(("chart", which))
            .w_full()
            .h(px(chart::HEIGHT))
            .flex_none()
            .on_mouse_move(cx.listener(move |b, e: &MouseMoveEvent, _, cx| {
                let p = critical_core::view::px(f32::from(e.position.x), f32::from(e.position.y));
                b.chart_hover = Some((which, p));
                cx.notify();
            }))
            .on_hover(cx.listener(move |b, hovered: &bool, _, cx| {
                if !hovered && b.chart_hover.is_some_and(|(w, _)| w == which) {
                    b.chart_hover = None;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let shapes = {
                            let fonts = Fonts(window.text_system());
                            let mut p = Painter::new(&fonts);
                            this.read(cx).draw_chart(which, &mut p, from_bounds(bounds));
                            p.shapes
                        };
                        paint::draw(window, cx, &shapes);
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn draw_chart(&self, which: usize, p: &mut Painter, rect: CBounds) {
        let Some(m) = self.s.selection.single_member() else {
            return;
        };
        let (design, analysis) = match &self.s.test {
            Some(t) => (&t.design, &t.analysis),
            None => (&self.s.design, &self.s.analysis),
        };
        let Some(member) = design.members.get(m) else {
            return;
        };
        let at: Option<Px> = self
            .chart_hover
            .filter(|(w, _)| *w == which)
            .map(|(_, p)| p);
        if which == 0 {
            chart::buckling(p, rect, member.stock, &analysis.members[m], at);
        } else {
            let truck = self
                .s
                .test
                .as_ref()
                .filter(|t| !t.collapsing)
                .map(|t| t.front);
            chart::influence(p, rect, analysis, m, truck, at);
        }
    }

    fn joint_details(&self, j: usize) -> Vec<AnyElement> {
        let s = &self.s;
        let p = s.design.joints[j];
        let kind = s.site.fixed.get(j).map(|f| f.kind);
        let mut out = vec![
            section_title(readout::joint_title(kind)).into_any_element(),
            kv("x", format!("{:.2} m", p.x), true).into_any_element(),
            kv("y", format!("{:+.2} m", p.y), true).into_any_element(),
            kv("連接的桿件", format!("{}", s.design.joint_degree(j)), true).into_any_element(),
            muted(if kind.is_some() {
                "固定節點，不能移動或刪除"
            } else {
                "方向鍵可以一格一格移動"
            })
            .into_any_element(),
        ];
        if let Some(support) = s.site.fixed.get(j).and_then(|f| f.support) {
            let front = s.test.as_ref().map(|t| t.front);
            let reactions = s.analysis.reactions_at(&s.site, front.unwrap_or(-100.0));
            if let Some((_, r)) = reactions.iter().find(|(k, _)| *k == j) {
                out.push(space(6.0));
                out.push(
                    section_title(if front.is_some() {
                        "目前反力"
                    } else {
                        "靜載反力"
                    })
                    .into_any_element(),
                );
                out.push(kv("垂直", format!("{:.0} kN", r.y), true).into_any_element());
                if support == Support::Pin {
                    out.push(kv("水平", format!("{:.0} kN", r.x), true).into_any_element());
                }
            }
        }
        out
    }

    pub fn bottom_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.s.mode {
            Mode::Design => self.status_bar(),
            Mode::Test => self.test_bar(window, cx),
            Mode::Demolish => self.demolition_bar(),
        };
        bar().border_t_1().child(content).into_any_element()
    }

    fn status_bar(&self) -> AnyElement {
        let (verdict, tone) = readout::status_verdict(&self.s);
        let a = &self.s.analysis;
        let count = |s: String| text(s, 12.0, Face::Mono, palette::GRAPHITE);
        h_flex()
            .w_full()
            .gap(px(8.))
            .child(text(verdict, 14.0, Face::Body, tone_color(tone)))
            .child(vseparator())
            .child(count(format!("桿件 {}", self.s.design.members.len())))
            .child(count(format!("節點 {}", self.s.design.joints.len())))
            .when(a.is_stable(), |d| {
                d.child(count(format!("最大應力比 {}", ratio_text(a.max_ratio))))
            })
            .child(div().flex_1())
            .child(muted(self.s.tool.hint()))
            .into_any_element()
    }

    fn test_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(t) = &self.s.test else {
            return div().into_any_element();
        };
        let (playing, finished, collapsing) = (t.playing, t.finished, t.collapsing);
        let end = t.end().max(0.01) as f32;
        let (front, speed, ex, auto) = (t.front, t.speed, t.exaggeration, t.auto_exaggeration);
        let [_, mut truck_max, mut ex_max] = self.slider_max;
        sync_slider(&self.truck, &mut truck_max, end, front as f32, window, cx);
        sync_slider(
            &self.exaggeration,
            &mut ex_max,
            (auto * 3.0).max(1.0),
            ex,
            window,
            cx,
        );
        self.slider_max[1] = truck_max;
        self.slider_max[2] = ex_max;
        let mut speeds = h_flex().gap(px(4.));
        for (i, sp) in [0.5, 1.0, 2.0].into_iter().enumerate() {
            speeds = speeds.child(
                Button::new(("speed", i))
                    .debug_selector(|| format!("speed-{i}"))
                    .ghost()
                    .label(format!("{sp}×"))
                    .selected(speed == sp)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(t) = &mut this.s.test {
                            t.speed = sp;
                        }
                        cx.notify();
                    })),
            );
        }
        h_flex()
            .w_full()
            .gap(px(8.))
            .child(
                Button::new("play")
                    .debug_selector(|| "play".into())
                    .label(if playing { "‖暫停" } else { "▶ 播放" })
                    .w(px(76.))
                    .h(px(28.))
                    .tooltip("空白鍵")
                    .disabled(finished || collapsing)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.toggle_play();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("restart")
                    .debug_selector(|| "restart".into())
                    .label("重來")
                    .h(px(28.))
                    .tooltip("R")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.s.restart_test();
                        cx.notify();
                    })),
            )
            .child(vseparator())
            .child(muted("卡車"))
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .debug_selector(|| "truck-slider".into())
                    .child(Slider::new(&self.truck).disabled(collapsing)),
            )
            .child(text(
                format!("{front:5.1} m"),
                12.5,
                Face::Mono,
                palette::GRAPHITE,
            ))
            .child(vseparator())
            .child(speeds)
            .child(vseparator())
            .child(muted("變形放大"))
            .child(
                div()
                    .w(px(80.))
                    .debug_selector(|| "exaggeration-slider".into())
                    .child(Slider::new(&self.exaggeration)),
            )
            .child(text(
                format!("×{ex:.0}"),
                12.0,
                Face::Mono,
                palette::GRAPHITE,
            ))
            .into_any_element()
    }

    pub fn overlays(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let result = match self.s.mode {
            Mode::Test => readout::test_card(&self.s),
            Mode::Demolish => readout::blast_card(&self.s),
            Mode::Design => None,
        };
        if let Some(c) = result {
            out.push(self.result_card(&c, cx));
        } else if self.s.mode == Mode::Demolish {
            out.extend(self.spot_card(cx));
        }
        if let (Some(tooltip), Some(at)) = (&self.tooltip, self.pointer.hover)
            && !self.pointer.pressed()
        {
            let origin = self.s.camera.rect.min;
            out.push(
                v_flex()
                    .absolute()
                    .left(px(at.x - origin.x + 14.))
                    .top(px(at.y - origin.y + 18.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .bg(color(palette::WHITE))
                    .border_1()
                    .border_color(color(palette::GRID))
                    .shadow_md()
                    .children(tooltip.lines().map(|l| body(l.to_string())))
                    .into_any_element(),
            );
        }
        out
    }

    fn result_card(&self, c: &Card, cx: &mut Context<Self>) -> AnyElement {
        let size = match c.tone {
            Tone::Pass | Tone::Plain => 18.0,
            Tone::Fail | Tone::Miss => 17.0,
        };
        let mut items =
            vec![text(c.title.clone(), size, Face::Bold, tone_color(c.tone)).into_any_element()];
        if let Some(stars) = c.stars {
            items.push(
                text(star_text(stars), 24.0, Face::Body, palette::SAFETY_DEEP).into_any_element(),
            );
        }
        if let Some((kind, score)) = &c.score {
            let face = match kind {
                Score::Cost => Face::MonoBold,
                Score::Points => Face::Bold,
            };
            items.push(text(score.clone(), 15.0, face, palette::GRAPHITE).into_any_element());
        }
        items.push(soft(c.detail.clone()).into_any_element());
        items.push(
            h_flex()
                .gap(px(8.))
                .pt(px(8.))
                .child(
                    primary("card-primary", c.primary)
                        .debug_selector(|| "card-primary".into())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            match this.s.mode {
                                Mode::Demolish => this.s.rearm(),
                                _ => this.s.back_to_design_showing_failures(),
                            }
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("card-secondary")
                        .debug_selector(|| "card-secondary".into())
                        .label(c.secondary)
                        .h(px(30.))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            match this.s.mode {
                                Mode::Demolish => this.s.clear_charges(),
                                _ => this.s.restart_test(),
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        h_flex()
            .absolute()
            .top(px(18.))
            .left_0()
            .right_0()
            .justify_center()
            .child(
                card(items)
                    .id("result")
                    .debug_selector(|| "result".into())
                    .w(px(340.))
                    .occlude(),
            )
            .into_any_element()
    }

    pub fn open_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.s.dialogs.save_as = Some(String::new());
        self.s.dialogs.save_error = None;
        self.save_name.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
    }

    pub fn confirm_save(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let name = self.save_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.s.store.save_as(&name, &self.s.design).is_ok() {
            self.s.dirty_store = true;
            self.s.dialogs.save_error = None;
            self.s.dialogs.save_as = None;
            self.s.toast(format!("已儲存「{name}」"), ToastKind::Info);
        } else {
            self.s.dialogs.save_error = Some(readout::STORE_FULL.to_string());
        }
        cx.notify();
    }

    pub fn open_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.s.dialogs.import = Some(String::new());
        self.s.dialogs.import_error = None;
        self.import_text.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
    }

    fn confirm_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.import_text.read(cx).value().trim().to_string();
        if code.is_empty() {
            return;
        }
        self.s.leave_test();
        if self.s.import(&code) {
            self.s.dialogs.import = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn show_share(
        &mut self,
        kind: Shared,
        code: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
        self.share_text
            .update(cx, |s, cx| s.set_value(code.clone(), window, cx));
        window.focus(&self.focus, cx);
        self.s.dialogs.share = Some((kind, code));
    }

    pub fn copy_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.s.share_url(None);
        self.show_share(Shared::Link, url, window, cx);
    }

    pub fn copy_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = critical_core::share::to_json(&self.s.design);
        self.show_share(Shared::Code, code, window, cx);
    }

    pub fn dialog_layer(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = &self.s.dialogs;
        let error = |e: &Option<String>| {
            e.as_ref().map(|e| {
                text(format!("✕ {e}"), 14.0, Face::Body, palette::COMPRESSION)
                    .debug_selector(|| "dialog-error".into())
                    .into_any_element()
            })
        };
        let (width, items): (f32, Vec<AnyElement>) = if d.save_as.is_some() {
            let ok = !self.save_name.read(cx).value().trim().is_empty();
            let mut v = vec![
                text("另存新檔", 16.0, Face::Bold, palette::GRAPHITE).into_any_element(),
                muted("同名的存檔會被覆蓋").into_any_element(),
                Input::new(&self.save_name).into_any_element(),
            ];
            v.extend(error(&d.save_error));
            v.push(
                self.dialog_buttons(
                    primary("save-ok", "儲存")
                        .debug_selector(|| "save-ok".into())
                        .disabled(!ok)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.confirm_save(window, cx)
                        })),
                    Some("取消"),
                    cx,
                ),
            );
            (320.0, v)
        } else if d.import.is_some() {
            let ok = !self.import_text.read(cx).value().trim().is_empty();
            let mut v = vec![
                text("匯入分享連結或代碼", 16.0, Face::Bold, palette::GRAPHITE).into_any_element(),
                muted(readout::IMPORT_NOTE).into_any_element(),
                Textarea::new(&self.import_text).into_any_element(),
            ];
            v.extend(error(&d.import_error));
            v.push(
                self.dialog_buttons(
                    primary("import-ok", "匯入")
                        .debug_selector(|| "import-ok".into())
                        .disabled(!ok)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.confirm_import(window, cx)
                        })),
                    Some("取消"),
                    cx,
                ),
            );
            (380.0, v)
        } else if let Some((kind, shared)) = &d.share {
            let (title, note, _) = readout::share_text(*kind);
            let shared = shared.clone();
            let again = Button::new("share-again")
                .label("再複製一次")
                .h(px(30.))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(shared.clone()));
                }));
            let done = primary("share-done", "完成")
                .debug_selector(|| "share-done".into())
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.close_dialogs(window, cx)),
                );
            (
                400.0,
                vec![
                    text(title, 16.0, Face::Bold, palette::GRAPHITE).into_any_element(),
                    muted(note).into_any_element(),
                    div()
                        .font_family(MONO)
                        .child(Textarea::new(&self.share_text).readonly(true))
                        .into_any_element(),
                    h_flex()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(again)
                        .child(done)
                        .into_any_element(),
                ],
            )
        } else if d.about {
            (
                380.0,
                vec![
                    text("臨界 Critical", 17.0, Face::Bold, palette::GRAPHITE).into_any_element(),
                    body(format!("版本 {}", env!("CARGO_PKG_VERSION"))).into_any_element(),
                    soft(readout::ABOUT).pt(px(6.)).into_any_element(),
                    text(readout::FONT_CREDIT, 12.0, Face::Body, palette::MUTED)
                        .pt(px(6.))
                        .into_any_element(),
                    h_flex()
                        .child(
                            text(readout::SPONSOR, 14.0, Face::Body, palette::LINK)
                                .id("sponsor")
                                .debug_selector(|| "sponsor".into())
                                .py(px(6.))
                                .cursor_pointer()
                                .hover(|d| d.underline())
                                .on_click(|_: &ClickEvent, _, cx| {
                                    cx.open_url(readout::SPONSOR_URL)
                                }),
                        )
                        .into_any_element(),
                    self.dialog_buttons(
                        primary("about-close", "關閉").on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.close_dialogs(window, cx),
                        )),
                        None,
                        cx,
                    ),
                ],
            )
        } else {
            return None;
        };
        Some(
            div()
                .id("modal")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(color(palette::black_alpha(60)))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    v_flex()
                        .id("dialog")
                        .w(px(width + 32.))
                        .gap(px(8.))
                        .p(px(16.))
                        .rounded(px(10.))
                        .bg(color(palette::PANEL))
                        .border_1()
                        .border_color(color(palette::GRID))
                        .shadow_lg()
                        .children(items),
                )
                .into_any_element(),
        )
    }

    fn dialog_buttons(
        &self,
        ok: Button,
        cancel: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .gap(px(8.))
            .pt(px(4.))
            .child(ok)
            .children(cancel.map(|label| {
                Button::new("dialog-cancel")
                    .debug_selector(|| "dialog-cancel".into())
                    .label(label)
                    .h(px(30.))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_dialogs(window, cx)
                    }))
            }))
            .into_any_element()
    }
}

fn side(panel: gpui::Stateful<gpui::Div>, content: Vec<AnyElement>) -> AnyElement {
    panel
        .flex_none()
        .h_full()
        .bg(color(palette::PANEL))
        .border_color(color(palette::GRID))
        .overflow_y_scroll()
        .child(v_flex().p(px(14.)).gap(px(4.)).children(content))
        .into_any_element()
}

fn legend() -> gpui::Div {
    let row = |ink: Rgba, label: &'static str| {
        h_flex()
            .gap(px(8.))
            .child(div().w(px(22.)).h(px(5.)).bg(color(ink)))
            .child(text(label, 12.0, Face::Body, palette::GRAPHITE_SOFT))
    };
    v_flex()
        .gap(px(4.))
        .pt(px(8.))
        .child(row(palette::TENSION, "拉力（＋）"))
        .child(row(palette::COMPRESSION, "壓力（−）"))
        .child(text("線越粗受力越大", 11.5, Face::Body, palette::MUTED))
}
