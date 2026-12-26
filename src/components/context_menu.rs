use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};

use crate::theme::{palette, styles, typography};

pub fn menu_card<'a, M: Clone + 'a>(
    target_name: &'a str,
    on_inspect: M,
    on_toggle: M,
    on_copy: M,
    on_remove: M,
    on_close: M,
) -> Element<'a, M> {
    container(
        column![
            text(target_name)
                .size(typography::SIZE_CAPTION)
                .color(palette::TEXT_MUTED),
            button(
                container(
                    text("Inspect Details")
                        .size(typography::SIZE_SUB)
                        .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(30)
            .padding([0, 10])
            .style(styles::btn_ghost)
            .on_press(on_inspect),
            button(
                container(
                    text("Pause / Resume")
                        .size(typography::SIZE_SUB)
                        .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(30)
            .padding([0, 10])
            .style(styles::btn_ghost)
            .on_press(on_toggle),
            button(
                container(
                    text("Copy Source URL")
                        .size(typography::SIZE_SUB)
                        .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(30)
            .padding([0, 10])
            .style(styles::btn_ghost)
            .on_press(on_copy),
            row![
                button(
                    container(
                        text("Remove")
                            .size(typography::SIZE_SUB)
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .height(30)
                .padding([0, 10])
                .style(styles::btn_danger)
                .on_press(on_remove),
                button(
                    container(
                        text("Close")
                            .size(typography::SIZE_SUB)
                            .align_y(Alignment::Center),
                    )
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                )
                .height(30)
                .padding([0, 10])
                .style(styles::btn_secondary)
                .on_press(on_close),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4)
        .width(220),
    )
    .padding(10)
    .style(styles::context_menu_panel)
    .into()
}
