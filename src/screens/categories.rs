use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

use crate::components::{button as ui_btn, card, icons};
use crate::models::category::CategoryItem;
use crate::theme::{palette, spacing, styles, typography};

pub fn view<'a, M: Clone + 'a>(
    categories: &'a [CategoryItem],
    on_new_category: M,
    on_edit_category: impl Fn(usize) -> M + 'a,
) -> Element<'a, M> {
    let header =
        row![
        text("Automatically route incoming downloads by extension and manage per-category storage.")
            .size(typography::SIZE_BODY - 0.5)
            .color(palette::TEXT_SECONDARY),
        space::horizontal(),
        ui_btn::primary("+ New Category", on_new_category),
    ]
        .align_y(Alignment::Center);

    let mut grid = column![].spacing(spacing::GUTTER);
    for (row_idx, chunk) in categories.chunks(3).enumerate() {
        let mut r = row![].spacing(spacing::GUTTER);
        for (col_idx, c) in chunk.iter().enumerate() {
            let idx = row_idx * 3 + col_idx;
            let chip: Element<'a, M> =
                container(icons::category_icon(&c.name, 17.0, palette::ACCENT_CYAN))
                    .width(30)
                    .height(30)
                    .center_x(30)
                    .center_y(30)
                    .style(styles::icon_chip)
                    .into();

            let c_el = card::card(
                column![
                    row![
                        chip,
                        column![
                            text(&c.name)
                                .size(typography::SIZE_SECTION)
                                .font(typography::FONT_UI_SEMIBOLD)
                                .color(palette::SILVER_HI),
                            text(format!("{} files indexed", c.item_count))
                                .size(typography::SIZE_CAPTION)
                                .color(palette::TEXT_MUTED),
                        ]
                        .spacing(2),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(&c.extensions)
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::ACCENT_CYAN),
                    text(&c.directory)
                        .size(typography::SIZE_CAPTION)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_MUTED),
                    ui_btn::secondary("Edit Rules", on_edit_category(idx)),
                ]
                .spacing(10),
            );
            r = r.push(container(c_el).width(Length::Fill));
        }
        for _ in chunk.len()..3 {
            r = r.push(container("").width(Length::Fill));
        }
        grid = grid.push(r);
    }

    column![header, grid].spacing(spacing::XL).into()
}
