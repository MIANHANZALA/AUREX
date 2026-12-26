use iced::widget::{button, container, row, text};
use iced::{Alignment, Element, Length};

use crate::theme::{styles, typography};

fn centered<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

pub fn primary<'a, M: Clone + 'a>(label: &'a str, on_press: M) -> Element<'a, M> {
    button(centered(
        text(label)
            .size(typography::SIZE_SUB + 0.5)
            .font(typography::FONT_UI_SEMIBOLD)
            .align_y(Alignment::Center),
    ))
    .padding([0, 14])
    .height(34)
    .style(styles::btn_primary)
    .on_press(on_press)
    .into()
}

pub fn primary_with_icon<'a, M: Clone + 'a>(
    icon: Element<'a, M>,
    label: &'a str,
    on_press: M,
) -> Element<'a, M> {
    button(centered(
        row![
            icon,
            text(label)
                .size(typography::SIZE_SUB + 0.5)
                .font(typography::FONT_UI_SEMIBOLD)
                .align_y(Alignment::Center),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ))
    .padding([0, 14])
    .height(34)
    .style(styles::btn_primary)
    .on_press(on_press)
    .into()
}

pub fn secondary<'a, M: Clone + 'a>(label: &'a str, on_press: M) -> Element<'a, M> {
    button(centered(
        text(label)
            .size(typography::SIZE_SUB + 0.5)
            .font(typography::FONT_UI_MEDIUM)
            .align_y(Alignment::Center),
    ))
    .padding([0, 12])
    .height(34)
    .style(styles::btn_secondary)
    .on_press(on_press)
    .into()
}

pub fn secondary_with_icon<'a, M: Clone + 'a>(
    icon: Element<'a, M>,
    label: &'a str,
    on_press: M,
) -> Element<'a, M> {
    button(centered(
        row![
            icon,
            text(label)
                .size(typography::SIZE_SUB + 0.5)
                .font(typography::FONT_UI_MEDIUM)
                .align_y(Alignment::Center),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ))
    .padding([0, 12])
    .height(34)
    .style(styles::btn_secondary)
    .on_press(on_press)
    .into()
}

pub fn ghost<'a, M: Clone + 'a>(label: &'a str, on_press: M) -> Element<'a, M> {
    button(centered(
        text(label)
            .size(typography::SIZE_SUB)
            .font(typography::FONT_UI_MEDIUM)
            .align_y(Alignment::Center),
    ))
    .padding([0, 10])
    .height(32)
    .style(styles::btn_ghost)
    .on_press(on_press)
    .into()
}

pub fn danger<'a, M: Clone + 'a>(label: &'a str, on_press: M) -> Element<'a, M> {
    button(centered(
        text(label)
            .size(typography::SIZE_SUB + 0.5)
            .font(typography::FONT_UI_MEDIUM)
            .align_y(Alignment::Center),
    ))
    .padding([0, 12])
    .height(34)
    .style(styles::btn_danger)
    .on_press(on_press)
    .into()
}
