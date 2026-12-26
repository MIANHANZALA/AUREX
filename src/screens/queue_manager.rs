use crate::components::{badge, button as ui_btn, card};
use crate::models::download::DownloadItem;
use crate::models::queue::{QueueItem, QueueState};
use crate::theme::{palette, spacing, styles, typography};
use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'a>(
    queues: &'a [QueueItem],
    selected: u64,
    downloads: &'a [DownloadItem],
    on_select: impl Fn(u64) -> M + 'a,
    on_toggle: impl Fn(u64) -> M + 'a,
    on_bump: impl Fn(u64) -> M + 'a,
    on_stop: impl Fn(u64) -> M + 'a,
    on_concurrency: impl Fn(u64, u32) -> M + 'a,
    on_reorder: impl Fn(u64, bool) -> M + 'a,
    on_move: impl Fn(u64, u64) -> M + 'a,
) -> Element<'a, M> {
    let mut grid = column![].spacing(spacing::GUTTER);
    for chunk in queues.chunks(3) {
        let mut line = row![].spacing(spacing::GUTTER);
        for q in chunk {
            let running = q.state == QueueState::Running;
            let is_selected = q.id == selected;
            let tile = card::card(
                column![
                    row![
                        column![
                            text(&q.name)
                                .size(typography::SIZE_SECTION)
                                .font(typography::FONT_UI_SEMIBOLD)
                                .color(if is_selected {
                                    palette::ACCENT_CYAN
                                } else {
                                    palette::SILVER_HI
                                }),
                            text(format!(
                                "Priority: {} · Max {}",
                                q.priority.label(),
                                q.max_concurrent
                            ))
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_MUTED)
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        badge::queue_badge(q.state)
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text("Active / Pending")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_MUTED),
                        space::horizontal(),
                        text(format!("{} / {}", q.active_count, q.pending_count))
                            .font(typography::FONT_MONO)
                            .color(palette::TEXT_PRIMARY)
                    ]
                    .padding([6, 0])
                    .align_y(Alignment::Center),
                    container("")
                        .height(1)
                        .width(Length::Fill)
                        .style(styles::hairline_h),
                    row![
                        text("Speed Limit")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_MUTED),
                        space::horizontal(),
                        text(&q.speed_limit)
                            .font(typography::FONT_MONO)
                            .color(palette::TEXT_PRIMARY)
                    ]
                    .padding([6, 0])
                    .align_y(Alignment::Center),
                    row![
                        ui_btn::primary(
                            if running {
                                "Pause Queue"
                            } else {
                                "Start Queue"
                            },
                            on_toggle(q.id)
                        ),
                        ui_btn::secondary("↑", on_bump(q.id)),
                        ui_btn::secondary(
                            "-",
                            on_concurrency(q.id, q.max_concurrent.saturating_sub(1).max(1))
                        ),
                        ui_btn::secondary(
                            "+",
                            on_concurrency(q.id, (q.max_concurrent + 1).min(16))
                        ),
                        ui_btn::ghost(
                            if is_selected { "Selected" } else { "Select" },
                            on_select(q.id)
                        ),
                        ui_btn::ghost("Stop", on_stop(q.id)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                ]
                .spacing(8),
            );
            line = line.push(container(tile).width(Length::Fill));
        }
        for _ in chunk.len()..3 {
            line = line.push(container("").width(Length::Fill));
        }
        grid = grid.push(line);
    }

    let selected_queue = queues.iter().find(|q| q.id == selected);
    let selected_name = selected_queue
        .map(|q| q.name.as_str())
        .unwrap_or("Primary Queue");
    let mut items: Vec<&DownloadItem> = downloads
        .iter()
        .filter(|d| d.queue_id == selected)
        .collect();
    items.sort_by_key(|d| (d.queue_position, d.id));
    let other_queues: Vec<&QueueItem> = queues.iter().filter(|q| q.id != selected).collect();

    let mut list = column![
        row![
            text(format!("Queue Items — {selected_name}"))
                .size(typography::SIZE_SECTION)
                .font(typography::FONT_UI_SEMIBOLD)
                .color(palette::SILVER_HI),
            space::horizontal(),
            text(format!("{} item(s)", items.len()))
                .size(typography::SIZE_CAPTION)
                .font(typography::FONT_MONO)
                .color(palette::TEXT_MUTED),
        ]
        .align_y(Alignment::Center)
    ]
    .spacing(10);

    if items.is_empty() {
        list = list.push(
            text("No transfers assigned to this queue.")
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_MUTED),
        );
    } else {
        for d in items.into_iter().take(25) {
            let mut actions = row![
                ui_btn::secondary("↑", on_reorder(d.id, true)),
                ui_btn::secondary("↓", on_reorder(d.id, false)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            for target in other_queues.iter().take(2) {
                let label = target.name.split_whitespace().next().unwrap_or("Move");
                actions = actions.push(ui_btn::ghost(label, on_move(d.id, target.id)));
            }
            list = list.push(
                container(
                    row![
                        column![
                            text(&d.name)
                                .size(typography::SIZE_SUB)
                                .font(typography::FONT_UI_SEMIBOLD)
                                .color(palette::TEXT_PRIMARY),
                            text(format!("{} · {:.1}%", d.status.label(), d.progress))
                                .size(typography::SIZE_CAPTION)
                                .font(typography::FONT_MONO)
                                .color(palette::TEXT_MUTED),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        actions,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(styles::card_nested),
            );
        }
    }

    column![grid, card::card(list)]
        .spacing(spacing::GUTTER)
        .into()
}
