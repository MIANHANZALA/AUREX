use iced::widget::{column, container, mouse_area, space};
use iced::{Element, Length};

use crate::theme::styles;

pub fn modal_overlay<'a, M: Clone + 'a>(
    body: Element<'a, M>,
    progress: f32,
    on_close: M,
) -> Element<'a, M> {
    let p = progress.clamp(0.0, 1.0);
    let slide_offset = (1.0 - p) * 26.0;

    let panel = container(body)
        .width(500)
        .padding([24, 26])
        .style(styles::modal_panel);

    let centered = container(column![space::vertical().height(slide_offset), panel])
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(styles::modal_backdrop(p));

    mouse_area(centered).on_right_press(on_close).into()
}
