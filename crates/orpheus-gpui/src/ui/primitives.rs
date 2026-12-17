//! Core UI primitives styled after `app/src/styles.css`.

use gpui::{AnyElement, Div, ElementId, FontWeight, SharedString, Stateful, div, img, prelude::*, px};

use crate::assets::avatar_path;
use crate::state::board::ColumnId;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    White,
    Turn,
    Ghost,
    Danger,
    DangerSolid,
}

pub fn dot(column: ColumnId) -> Div {
    let base = div().size(px(8.0)).rounded_full().flex_none();
    match column {
        ColumnId::Turn => base.bg(theme::turn()),
        ColumnId::Working => base.bg(theme::text()),
        ColumnId::Done => base.bg(theme::done()),
        ColumnId::Idle => base.border(px(1.5)).border_color(theme::faint()),
    }
}

pub fn kbd(label: impl Into<SharedString>, on_light: bool) -> Div {
    let (fg, border) = if on_light {
        (gpui::rgb(0x3a3a3a).into(), gpui::rgb(0xc4c4c4).into())
    } else {
        (theme::faint(), theme::line())
    };
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(border)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(fg)
        .child(label.into())
}

pub fn btn(id: impl Into<ElementId>, kind: BtnKind, small: bool) -> Stateful<Div> {
    let h = if small { px(28.0) } else { px(32.0) };
    let px_pad = if small { px(10.0) } else { px(12.0) };
    let text_sz = if small { px(13.0) } else { px(14.0) };

    let base = div()
        .id(id)
        .h(h)
        .px(px_pad)
        .rounded(px(8.0))
        .border_1()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .text_size(text_sz)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .flex_none();

    match kind {
        BtnKind::Default => base
            .bg(theme::s2())
            .border_color(theme::line())
            .text_color(theme::text())
            .hover(|s| s.bg(theme::s3()).border_color(theme::line2())),
        BtnKind::White => base
            .bg(theme::text())
            .border_color(theme::text())
            .text_color(theme::bg())
            .hover(|s| s.bg(gpui::white())),
        BtnKind::Turn => base
            .bg(theme::turn())
            .border_color(theme::turn())
            .text_color(theme::turn_ink())
            .hover(|s| s.bg(gpui::rgb(0xffa060))),
        BtnKind::Ghost => base
            .bg(gpui::transparent_black())
            .border_color(gpui::transparent_black())
            .text_color(theme::muted())
            .hover(|s| s.bg(theme::s2()).text_color(theme::text())),
        BtnKind::Danger => base
            .bg(gpui::transparent_black())
            .border_color(gpui::rgba(0xf8717166))
            .text_color(theme::del())
            .hover(|s| s.bg(theme::del_soft()).border_color(theme::del())),
        BtnKind::DangerSolid => base
            .bg(theme::del())
            .border_color(theme::del())
            .text_color(theme::del_ink()),
    }
}

pub fn avatar(avatar_name: Option<&str>, size_px: f32) -> AnyElement {
    img(avatar_path(avatar_name))
        .size(px(size_px))
        .rounded(px(4.0))
        .flex_none()
        .into_any_element()
}

pub fn agent_icon(kind: orpheus_core::agent::AgentKind, size_px: f32) -> AnyElement {
    match kind {
        orpheus_core::agent::AgentKind::Claude => img("agents/claude.svg")
            .size(px(size_px))
            .flex_none()
            .into_any_element(),
        orpheus_core::agent::AgentKind::Codex => img("agents/codex.svg")
            .size(px(size_px))
            .flex_none()
            .into_any_element(),
        orpheus_core::agent::AgentKind::OpenCode => img("agents/opencode.svg")
            .size(px(size_px))
            .flex_none()
            .into_any_element(),
        orpheus_core::agent::AgentKind::Antigravity => img("agents/antigravity.svg")
            .size(px(size_px))
            .flex_none()
            .into_any_element(),
        orpheus_core::agent::AgentKind::Shell => div()
            .size(px(size_px))
            .rounded(px(3.0))
            .bg(theme::s3())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.0))
            .text_color(theme::muted())
            .child(">_")
            .into_any_element(),
    }
}

pub fn opt_pill(id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    let base = div()
        .id(id)
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .bg(theme::s2())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .text_size(px(13.0))
        .cursor_pointer()
        .flex_none();
    if active {
        base.border_color(theme::text())
            .text_color(theme::text())
            .font_weight(FontWeight::MEDIUM)
    } else {
        base.border_color(theme::line())
            .text_color(theme::muted())
            .hover(|s| s.border_color(theme::line2()).text_color(theme::text()))
    }
}

pub fn toggle_switch(on: bool) -> Div {
    div()
        .w(px(28.0))
        .h(px(16.0))
        .rounded(px(99.0))
        .bg(if on { theme::done() } else { theme::line2() })
        .p(px(2.0))
        .flex()
        .flex_row()
        .justify_end()
        .when(!on, |d| d.justify_start())
        .child(div().size(px(12.0)).rounded_full().bg(gpui::white()))
}

pub fn pmark(project: &str) -> Div {
    let letter = crate::state::board::base_name(project)
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    div()
        .size(px(16.0))
        .rounded(px(4.0))
        .bg(theme::s3())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.0))
        .text_color(theme::muted())
        .flex_none()
        .child(letter)
}
