use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Element, Length};

use crate::theme::{palette, spacing, styles, typography};

pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .padding([spacing::CARD_PAD_Y as u16, spacing::CARD_PAD_X as u16])
        .width(Length::Fill)
        .style(styles::card)
        .into()
}

pub fn hero_card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .padding([22, 24])
        .width(Length::Fill)
        .style(styles::hero_card)
        .into()
}

pub fn section_header<'a, M: 'a>(
    title: &'a str,
    subtitle: &'a str,
    trailing: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let left = column![
        text(title)
            .size(typography::SIZE_SECTION)
            .color(palette::TEXT_PRIMARY)
            .font(typography::FONT_UI_SEMIBOLD),
        text(subtitle)
            .size(typography::SIZE_CAPTION)
            .color(palette::TEXT_MUTED),
    ]
    .spacing(2);

    let mut r = row![left, space::horizontal()].align_y(Alignment::Center);
    if let Some(t) = trailing {
        r = r.push(t);
    }
    r.into()
}

#[allow(dead_code)]
pub fn status_chip<'a, M: Clone + 'a>(
    label: &'a str,
    value: String,
    accent: iced::Color,
    on_press: M,
) -> Element<'a, M> {
    button(
        row![
            container("").width(7).height(7).style(styles::dot(accent)),
            text(label)
                .size(typography::SIZE_CAPTION)
                .color(palette::TEXT_MUTED),
            space::horizontal(),
            text(value)
                .size(typography::SIZE_SUB)
                .font(typography::FONT_MONO)
                .color(palette::TEXT_PRIMARY),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([11, 14])
    .style(styles::row_button(false, 0.0))
    .on_press(on_press)
    .into()
}
