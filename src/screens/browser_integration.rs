use crate::components::{badge, button as ui_btn, card, chart};
use crate::models::browser::{BrowserConnectionState as S, BrowserIntegration};
use crate::theme::{palette, spacing, typography};
use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

pub fn view<'a, M: Clone + 'a>(
    browsers: &'a [BrowserIntegration],
    spinner_angle: f32,
    on_test: impl Fn(&'static str) -> M + 'a,
    on_repair: impl Fn(&'static str) -> M + 'a,
    on_unregister: impl Fn(&'static str) -> M + 'a,
    on_guide: impl Fn(&'static str) -> M + 'a,
) -> Element<'a, M> {
    let mut grid = column![].spacing(spacing::GUTTER);
    for chunk in browsers.chunks(2) {
        let mut r = row![].spacing(spacing::GUTTER);
        for b in chunk {
            let (label, bg, fg, accent) = match b.state {
                S::Connected => (
                    "Connected",
                    palette::STATUS_DONE_SOFT,
                    palette::STATUS_DONE_TEXT,
                    palette::STATUS_DONE,
                ),
                S::HostReady => (
                    "Host Ready",
                    palette::STATUS_PAUSED_SOFT,
                    palette::STATUS_PAUSED_TEXT,
                    palette::ACCENT_CYAN,
                ),
                S::ExtensionNotInstalled => (
                    "Extension Not Installed",
                    palette::STATUS_PAUSED_SOFT,
                    palette::STATUS_PAUSED_TEXT,
                    palette::STATUS_PAUSED,
                ),
                S::RegistrationRequired => (
                    "Registration Required",
                    palette::STATUS_PAUSED_SOFT,
                    palette::STATUS_PAUSED_TEXT,
                    palette::STATUS_PAUSED,
                ),
                S::HostRegistrationError => (
                    "Host Registration Error",
                    palette::STATUS_FAILED_SOFT,
                    palette::STATUS_FAILED_TEXT,
                    palette::STATUS_FAILED,
                ),
                S::Disconnected => (
                    "Disconnected",
                    palette::STATUS_FAILED_SOFT,
                    palette::STATUS_FAILED_TEXT,
                    palette::STATUS_FAILED,
                ),
                S::BrowserNotInstalled => (
                    "Browser Not Installed",
                    palette::STATUS_PAUSED_SOFT,
                    palette::TEXT_MUTED,
                    palette::TEXT_MUTED,
                ),
            };
            let is_installed = b.installed && b.state != S::BrowserNotInstalled;
            let ping: Element<'a, M> = if b.pinging {
                row![
                    chart::spinner(spinner_angle, 14.0, palette::ACCENT_CYAN),
                    text("Pinging…")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::ACCENT_CYAN)
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                text(
                    b.last_ping_ms
                        .map(|ms| format!("Ping {ms:.1} ms"))
                        .unwrap_or_else(|| {
                            if !is_installed {
                                "Not installed".into()
                            } else {
                                "Awaiting test".into()
                            }
                        }),
                )
                .size(typography::SIZE_CAPTION)
                .font(typography::FONT_MONO)
                .color(palette::TEXT_MUTED)
                .into()
            };
            let mut actions = row![].spacing(6).align_y(Alignment::Center);
            match b.state {
                S::HostRegistrationError => {
                    actions = actions
                        .push(ui_btn::primary("Fix Now", on_repair(b.id)))
                        .push(ui_btn::secondary("Test Connection", on_test(b.id)))
                        .push(ui_btn::ghost("Unregister", on_unregister(b.id)))
                        .push(ui_btn::ghost("Guide", on_guide(b.id)));
                }
                S::RegistrationRequired => {
                    actions = actions
                        .push(ui_btn::primary("Register", on_repair(b.id)))
                        .push(ui_btn::ghost("Guide", on_guide(b.id)));
                }
                S::ExtensionNotInstalled => {
                    actions = actions
                        .push(ui_btn::secondary("Repair", on_repair(b.id)))
                        .push(ui_btn::ghost("Guide", on_guide(b.id)))
                        .push(ui_btn::ghost("Unregister", on_unregister(b.id)))
                        .push(ui_btn::ghost("Test Connection", on_test(b.id)));
                }
                S::HostReady | S::Connected | S::Disconnected => {
                    actions = actions
                        .push(ui_btn::secondary("Test Connection", on_test(b.id)))
                        .push(ui_btn::ghost("Repair", on_repair(b.id)))
                        .push(ui_btn::ghost("Unregister", on_unregister(b.id)))
                        .push(ui_btn::ghost("Guide", on_guide(b.id)));
                }
                S::BrowserNotInstalled => {
                    actions = actions.push(
                        text("Install browser to enable integration")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_MUTED),
                    );
                }
            }
            let subtitle = if is_installed {
                format!("Version {} · {}", b.version, b.host_status)
            } else {
                "Not installed on this PC".into()
            };
            let mut content = column![
                row![
                    column![
                        text(b.name)
                            .size(typography::SIZE_SECTION)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        text(subtitle)
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_MUTED)
                    ]
                    .spacing(3),
                    space::horizontal(),
                    badge::pill(label, bg, fg, accent)
                ]
                .align_y(Alignment::Center)
            ];
            if b.state != S::Connected && !b.detail.is_empty() {
                content = content.push(
                    text(&b.detail)
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_SECONDARY),
                );
            }
            content = content.push(
                row![actions, space::horizontal(), ping]
                    .spacing(8)
                    .align_y(Alignment::Center),
            );
            r = r.push(container(card::card(content.spacing(12))).width(Length::Fill));
        }
        grid = grid.push(r);
    }
    let guide = card::card(
        column![
            text("Native Messaging Setup Guide")
                .size(typography::SIZE_SECTION)
                .font(typography::FONT_UI_SEMIBOLD)
                .color(palette::SILVER_HI),
            text("1. Install the AUREX Download Capture extension in your Chromium browser.")
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_SECONDARY),
            text("2. Register the native messaging host manifest in the OS user profile.")
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_SECONDARY),
            text("3. Test the connection to verify the native host.")
                .size(typography::SIZE_SUB)
                .color(palette::TEXT_SECONDARY)
        ]
        .spacing(10),
    );
    column![grid, guide].spacing(spacing::GUTTER).into()
}
