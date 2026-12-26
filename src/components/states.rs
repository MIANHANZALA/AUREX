use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length};

use crate::components::chart;
use crate::theme::{palette, typography};

pub fn empty_state<'a, M: 'a>(title: &'a str, subtitle: &'a str) -> Element<'a, M> {
    container(
        iced::widget::column![
            text(title)
                .size(typography::SIZE_SECTION)
                .color(palette::TEXT_PRIMARY)
                .font(typography::FONT_UI_SEMIBOLD),
            text(subtitle)
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_MUTED),
        ]
        .spacing(6)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([36, 20])
    .center_x(Length::Fill)
    .into()
}

pub fn loading_state<'a, M: 'a>(label: &'a str, spinner_angle: f32) -> Element<'a, M> {
    container(
        row![
            chart::spinner(spinner_angle, 20.0, palette::ACCENT_CYAN),
            text(label)
                .size(typography::SIZE_BODY)
                .color(palette::TEXT_SECONDARY),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([20, 14])
    .into()
}
