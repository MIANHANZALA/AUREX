use iced::Element;
use iced::widget::{container, text, tooltip as iced_tooltip};

use crate::theme::{styles, typography};

pub fn with_tooltip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    label: &'a str,
) -> Element<'a, M> {
    iced_tooltip(
        content,
        container(text(label).size(typography::SIZE_CAPTION))
            .padding([5, 8])
            .style(styles::tooltip_box),
        iced_tooltip::Position::Bottom,
    )
    .into()
}
