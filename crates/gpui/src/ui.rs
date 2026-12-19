use critical_core::palette::{self, Rgba};
use gpui::{AnyElement, Div, FontWeight, ParentElement, SharedString, Styled, div, px};
use gpui_component::{h_flex, v_flex};

use crate::theme::{MONO, color};

#[derive(Clone, Copy)]
pub enum Face {
    Body,
    Bold,
    Mono,
    MonoBold,
}

pub fn text(s: impl Into<SharedString>, size: f32, face: Face, ink: Rgba) -> Div {
    let d = div()
        .text_size(px(size))
        .text_color(color(ink))
        .child(s.into());
    match face {
        Face::Body => d,
        Face::Bold => d.font_weight(FontWeight::SEMIBOLD),
        Face::Mono => d.font_family(MONO),
        Face::MonoBold => d.font_family(MONO).font_weight(FontWeight::SEMIBOLD),
    }
}

pub fn body(s: impl Into<SharedString>) -> Div {
    text(s, 14.0, Face::Body, palette::GRAPHITE)
}

pub fn soft(s: impl Into<SharedString>) -> Div {
    text(s, 14.0, Face::Body, palette::GRAPHITE_SOFT)
}

pub fn muted(s: impl Into<SharedString>) -> Div {
    text(s, 14.0, Face::Body, palette::MUTED)
}

pub fn small(s: impl Into<SharedString>, ink: Rgba) -> Div {
    text(s, 11.5, Face::Body, ink)
}

pub fn section_title(s: impl Into<SharedString>) -> Div {
    text(s, 13.0, Face::Bold, palette::GRAPHITE_SOFT).pt(px(4.))
}

pub fn kv(key: impl Into<SharedString>, value: impl Into<SharedString>, mono: bool) -> Div {
    let value = if mono {
        text(value, 12.5, Face::Mono, palette::GRAPHITE)
    } else {
        body(value)
    };
    h_flex()
        .w_full()
        .justify_between()
        .gap_2()
        .child(soft(key))
        .child(value)
}

pub fn separator() -> Div {
    div()
        .w_full()
        .h(px(1.))
        .my(px(10.))
        .bg(color(palette::GRID))
}

pub fn vseparator() -> Div {
    div()
        .w(px(1.))
        .h(px(20.))
        .mx(px(4.))
        .bg(color(palette::GRID))
}

pub fn well(children: impl IntoIterator<Item = AnyElement>) -> Div {
    v_flex()
        .w_full()
        .gap(px(4.))
        .p(px(10.))
        .rounded(px(6.))
        .bg(color(palette::PAPER))
        .children(children)
}

pub fn card(children: impl IntoIterator<Item = AnyElement>) -> Div {
    v_flex()
        .gap(px(4.))
        .p(px(16.))
        .rounded(px(10.))
        .bg(color(palette::WHITE))
        .border_1()
        .border_color(color(palette::GRID))
        .shadow_lg()
        .children(children)
}
