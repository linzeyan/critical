use critical_core::demolition::{self, Charge};
use critical_core::palette;
use critical_core::readout;
use critical_core::session::{Preview, Target};
use critical_core::text::{charge_name, limit_text, plan_text, spot_title, tally_text};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Selectable as _, h_flex, v_flex};

use crate::bridge::Bridge;
use crate::panels::space;
use crate::theme::color;
use crate::ui::{Face, body, kv, muted, section_title, separator, small, soft, text, well};

const CARD: (f32, f32) = (232.0, 244.0);

impl Bridge {
    pub fn demolition_tools(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(d) = &self.s.demolition else {
            return Vec::new();
        };
        let (target, charge, armed) = (d.target, d.charge, d.armed());
        let (count, summary) = (d.plan.len(), plan_text(&d.plan));
        let mut targets = h_flex().gap(px(6.));
        for (i, (t, label)) in [(Target::Level, "關卡"), (Target::Sandbox, "我的設計")]
            .into_iter()
            .enumerate()
        {
            targets = targets.child(
                Button::new(("target", i))
                    .debug_selector(|| format!("target-{i}"))
                    .label(label)
                    .flex_1()
                    .h(px(30.))
                    .selected(target == t)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if this.s.demolition.as_ref().is_some_and(|d| d.target != t) {
                            this.s.start_demolish(t);
                        }
                        cx.notify();
                    })),
            );
        }
        let mut out = vec![
            section_title("要炸的橋").into_any_element(),
            targets.into_any_element(),
            text(
                readout::target_note(target),
                12.0,
                Face::Body,
                palette::GRAPHITE_SOFT,
            )
            .into_any_element(),
            separator().into_any_element(),
            section_title("炸藥").into_any_element(),
        ];
        for (i, c) in Charge::ALL.into_iter().enumerate() {
            out.push(
                Button::new(("charge", i))
                    .debug_selector(|| format!("charge-{i}"))
                    .label(format!("{}  {} 點", charge_name(c), c.points()))
                    .w_full()
                    .h(px(30.))
                    .selected(charge == c)
                    .disabled(!armed)
                    .tooltip(limit_text(c))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.s.pick_charge(c);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            out.push(
                small(limit_text(c), palette::MUTED)
                    .pb(px(2.))
                    .into_any_element(),
            );
        }
        out.push(separator().into_any_element());
        out.push(section_title("已放的炸藥").into_any_element());
        out.push(text(summary, 15.0, Face::Bold, palette::GRAPHITE).into_any_element());
        out.push(
            Button::new("clear-charges")
                .debug_selector(|| "clear-charges".into())
                .label("清除炸藥")
                .h(px(30.))
                .disabled(count == 0 || !armed)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.s.clear_charges();
                    cx.notify();
                }))
                .into_any_element(),
        );
        out
    }

    pub fn demolition_inspector(&self) -> Vec<AnyElement> {
        let s = &self.s;
        let Some(d) = &s.demolition else {
            return Vec::new();
        };
        let mut out = vec![
            section_title(format!("場地 {} · {}", s.site.number, s.site.name)).into_any_element(),
            space(2.0),
        ];
        let Some((title, detail, rule)) = readout::goal_text(s) else {
            return out;
        };
        out.push(
            well([
                text(title, 20.0, Face::Bold, palette::GRAPHITE).into_any_element(),
                soft(detail).into_any_element(),
                small(rule, palette::MUTED).pt(px(4.)).into_any_element(),
            ])
            .p(px(12.))
            .into_any_element(),
        );
        if let Some(level) = d.level {
            let best = s.store.demolition_best(s.site.id);
            out.push(space(10.0));
            out.push(section_title("成績").into_any_element());
            out.push(
                well([
                    kv("★ 門檻", "達成目標", false).into_any_element(),
                    kv("★★ 門檻", format!("≤ {} 點", level.good), false).into_any_element(),
                    kv("★★★ 門檻", format!("≤ {} 點", level.par), false).into_any_element(),
                    kv(
                        "你的最佳",
                        best.map_or("—".into(), |p| format!("{p} 點")),
                        false,
                    )
                    .into_any_element(),
                ])
                .into_any_element(),
            );
        }
        out.push(space(10.0));
        out.push(section_title("怎麼玩").into_any_element());
        for line in readout::HOW_TO_DEMOLISH {
            out.push(soft(line).pb(px(2.)).into_any_element());
        }
        out
    }

    pub fn demolition_bar(&self) -> AnyElement {
        let Some((state, hint)) = readout::blast_state(&self.s) else {
            return div().into_any_element();
        };
        h_flex()
            .w_full()
            .gap(px(8.))
            .child(body(state))
            .child(div().flex_1())
            .child(muted(hint))
            .into_any_element()
    }

    pub fn spot_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.s.demolition.as_ref()?;
        let spot = d.selected?;
        let stack = d.plan.get(&spot).copied()?;
        let view = Preview::of(d, spot, false);
        let rect = self.s.camera.rect;
        let anchor = self.s.camera.to_screen(spot.at(&d.design));
        let (w, h) = CARD;
        let x = (anchor.x + 18.0)
            .min(rect.right() - w - 8.0)
            .max(rect.left() + 8.0)
            - rect.left();
        let y = (anchor.y + 18.0)
            .min(rect.bottom() - h - 8.0)
            .max(rect.top() + 8.0)
            - rect.top();
        let key = |id: (&'static str, usize), label: &'static str| {
            Button::new(id)
                .debug_selector(|| format!("{}-{}", id.0, id.1))
                .label(label)
                .w(px(30.))
                .h(px(28.))
        };
        let mut rows = v_flex().gap(px(4.)).pt(px(6.));
        for (i, c) in Charge::ALL.into_iter().enumerate() {
            let n = stack.count(c);
            rows = rows.child(
                h_flex()
                    .gap(px(6.))
                    .child(body(charge_name(c)))
                    .child(small(format!("{} 點", c.points()), palette::GRAPHITE_SOFT))
                    .child(div().flex_1())
                    .child(key(("less", i), "−").disabled(n == 0).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.s.remove_charge(spot, Some(c));
                            cx.notify();
                        },
                    )))
                    .child(
                        text(n.to_string(), 14.0, Face::Mono, palette::GRAPHITE)
                            .w(px(24.))
                            .text_center(),
                    )
                    .child(
                        key(("more", i), "+")
                            .disabled(n >= demolition::STACK_MAX)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.s.add_charge(spot, c);
                                cx.notify();
                            })),
                    ),
            );
        }
        let (cut, weak) = view.tally();
        let card = v_flex()
            .id("spot-card")
            .debug_selector(|| "spot-card".into())
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .p(px(12.))
            .gap(px(2.))
            .rounded(px(10.))
            .bg(color(palette::WHITE))
            .border_1()
            .border_color(color(palette::GRID))
            .shadow_lg()
            .occlude()
            .child(
                h_flex()
                    .justify_between()
                    .child(text(
                        spot_title(&d.design, spot),
                        14.0,
                        Face::Bold,
                        palette::GRAPHITE,
                    ))
                    .child(
                        Button::new("spot-close")
                            .debug_selector(|| "spot-close".into())
                            .ghost()
                            .label("✕")
                            .w(px(30.))
                            .h(px(28.))
                            .tooltip("關閉")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.s.deselect_spot();
                                cx.notify();
                            })),
                    ),
            )
            .child(rows)
            .child(soft(tally_text(cut, weak)).pt(px(4.)))
            .when(weak > 0, |c| {
                c.child(small(
                    "有缺口的桿件撐不住重新分配的受力就會斷",
                    palette::GRAPHITE_SOFT,
                ))
            })
            .child(
                div().pt(px(4.)).child(
                    Button::new("spot-drop")
                        .debug_selector(|| "spot-drop".into())
                        .label("拿掉這處的炸藥")
                        .h(px(28.))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.s.remove_spot(spot);
                            cx.notify();
                        })),
                ),
            );
        Some(card.into_any_element())
    }
}
