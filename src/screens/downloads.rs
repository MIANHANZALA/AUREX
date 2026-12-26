use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Element, Length};

use crate::components::{button as ui_btn, card, download_row, states};
use crate::models::download::{DownloadFilter, DownloadItem};
use crate::theme::{palette, spacing, styles, typography};

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    downloads: &'a [DownloadItem],
    active_filter: DownloadFilter,
    selected_id: u64,
    search_query: &'a str,
    on_filter: impl Fn(DownloadFilter) -> M + 'a,
    on_toggle_check: impl Fn(u64, bool) -> M + 'a + Copy,
    on_select_all: impl Fn(bool) -> M + 'a + Copy,
    on_select: impl Fn(u64) -> M + 'a,
    on_toggle_pause: impl Fn(u64) -> M + 'a,
    on_retry: impl Fn(u64) -> M + 'a,
    on_menu: impl Fn(u64) -> M + 'a,
    on_bulk_resume: M,
    on_bulk_pause: M,
    on_bulk_remove: M,
    tab_progress: f32,
) -> Element<'a, M> {
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    for f in DownloadFilter::ALL {
        let count = downloads.iter().filter(|d| f.matches(d.status)).count();
        let is_active = active_filter == f;
        tabs = tabs.push(
            button(
                container(
                    row![
                        text(f.label())
                            .size(typography::SIZE_SUB)
                            .font(if is_active {
                                typography::FONT_UI_SEMIBOLD
                            } else {
                                typography::FONT_UI
                            })
                            .align_y(Alignment::Center),
                        text(format!("{count}"))
                            .size(typography::SIZE_CAPTION)
                            .font(typography::FONT_MONO)
                            .color(if is_active {
                                palette::ACCENT_CYAN
                            } else {
                                palette::TEXT_MUTED
                            })
                            .align_y(Alignment::Center),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .height(34)
            .padding([0, 12])
            .style(styles::tab_button(is_active))
            .on_press(on_filter(f)),
        );
    }

    let q = search_query.trim().to_ascii_lowercase();
    let filtered: Vec<&DownloadItem> = downloads
        .iter()
        .filter(|d| {
            active_filter.matches(d.status)
                && (q.is_empty()
                    || d.name.to_ascii_lowercase().contains(&q)
                    || d.category.to_ascii_lowercase().contains(&q)
                    || d.url.to_ascii_lowercase().contains(&q))
        })
        .collect();
    let all_filtered_selected = !filtered.is_empty() && filtered.iter().all(|d| d.selected);

    let selected_count = downloads.iter().filter(|d| d.selected).count();
    let action_bar = row![tabs, space::horizontal()]
        .spacing(8)
        .align_y(Alignment::Center);
    let action_bar = action_bar
        .push(if selected_count > 0 {
            text(format!("{selected_count} selected"))
                .size(typography::SIZE_CAPTION)
                .font(typography::FONT_MONO)
                .color(palette::ACCENT_CYAN)
        } else {
            text("")
        })
        .push(ui_btn::secondary(
            if all_filtered_selected {
                "Deselect All"
            } else {
                "Select All"
            },
            on_select_all(!all_filtered_selected),
        ))
        .push(ui_btn::secondary("Resume Selected", on_bulk_resume))
        .push(ui_btn::secondary("Pause Selected", on_bulk_pause))
        .push(ui_btn::danger("Remove", on_bulk_remove));
    let filter_card = container(action_bar)
        .padding([12, 16])
        .width(Length::Fill)
        .style(styles::card);

    let headers = download_row::header_row(all_filtered_selected, on_select_all);
    let mut list = column![headers].spacing(spacing::SM);
    if filtered.is_empty() {
        list = list.push(card::card(states::empty_state(
            "No transfers match this filter",
            "Clear your search query or switch to another status tab.",
        )));
    } else {
        const MAX_RENDERED_ROWS: usize = 100;
        let total_filtered = filtered.len();
        for item in filtered.into_iter().take(MAX_RENDERED_ROWS) {
            let id = item.id;
            list = list.push(download_row::full_row(
                item,
                item.id == selected_id,
                move |checked| on_toggle_check(id, checked),
                on_select(id),
                on_toggle_pause(id),
                on_retry(id),
                on_menu(id),
            ));
        }
        if total_filtered > MAX_RENDERED_ROWS {
            list = list.push(
                container(
                    text(format!(
                        "Showing {MAX_RENDERED_ROWS} of {total_filtered} transfers — use search or filter tabs to narrow."
                    ))
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_MUTED),
                )
                .padding([8, 12]),
            );
        }
    }

    container(column![filter_card, list, container("").height(8)].spacing(spacing::LG))
        .padding(iced::Padding {
            top: (1.0 - tab_progress) * 12.0,
            ..Default::default()
        })
        .into()
}
