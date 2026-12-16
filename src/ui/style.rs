//! Shared visual primitives for a cohesive, modern desktop aesthetic.

use gpui_kit::component::*;
use gpui_kit::*;

/// Elevated primary card container.
pub fn surface_card(theme: &Theme) -> Div {
    v_flex()
        .p_5()
        .gap_4()
        .rounded(px(12.))
        .bg(theme.secondary.opacity(0.28))
        .border_1()
        .border_color(theme.border.opacity(0.85))
}

/// Nested tile inside a card (e.g. toggle tiles, sub-panels).
pub fn inner_tile(theme: &Theme, active: bool, accent: Hsla) -> Div {
    v_flex()
        .p_3()
        .gap_2()
        .rounded(px(10.))
        .border_1()
        .border_color(if active {
            accent.opacity(0.55)
        } else {
            theme.border.opacity(0.75)
        })
        .bg(if active {
            accent.opacity(0.08)
        } else {
            theme.background.opacity(0.55)
        })
}

/// Tinted rounded icon badge.
pub fn icon_badge(icon: IconName, color: Hsla) -> Div {
    div()
        .size(px(34.))
        .rounded(px(9.))
        .bg(color.opacity(0.14))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(icon).size(px(17.)).text_color(color))
}

/// Unified page header bar.
pub fn page_header(
    theme: &Theme,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    actions: impl IntoElement,
) -> Div {
    let sub: SharedString = subtitle.into();
    h_flex()
        .justify_between()
        .items_center()
        .pb_1()
        .child(
            v_flex()
                .gap(px(2.))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(sub),
                ),
        )
        .child(actions)
}

/// Segmented control pill container.
pub fn segmented_pill(theme: &Theme) -> Div {
    h_flex()
        .p(px(3.))
        .gap(px(3.))
        .rounded(px(9.))
        .bg(theme.background.opacity(0.7))
        .border_1()
        .border_color(theme.border.opacity(0.8))
}
