use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::{button, column, container, progress_bar, row, space, stack, text};
use iced::{Alignment, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::components::icons;
use crate::theme::{palette, spacing, styles, typography};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Downloads,
    DownloadDetails,
    Categories,
    QueueManager,
    Scheduler,
    VideoDownloader,
    BrowserIntegration,
    Settings,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Downloads => "Downloads",
            Self::DownloadDetails => "Download Details",
            Self::Categories => "Categories",
            Self::QueueManager => "Queue Manager",
            Self::Scheduler => "Scheduler",
            Self::VideoDownloader => "Video Downloader",
            Self::BrowserIntegration => "Browser Integration",
            Self::Settings => "Settings",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Dashboard => "Live telemetry and transfer workspace",
            Self::Downloads => "Filter, control, and inspect every transfer",
            Self::DownloadDetails => "Segment matrix, throughput history, and file metadata",
            Self::Categories => "Automatic extension rules and storage allocation",
            Self::QueueManager => "Multi-queue orchestration and priority tiers",
            Self::Scheduler => "Automated windows and bandwidth guardrails",
            Self::VideoDownloader => "Stream analysis and media format studio",
            Self::BrowserIntegration => "Chromium capture extensions and native host",
            Self::Settings => "System preferences, networking, and motion",
        }
    }

    /// Vertical index for the animated left-edge navigation indicator bar.
    pub fn indicator_y(self) -> f32 {
        // Exact layout math: nav_group=20, nav_item=36, space=10, column spacing=4.
        // Pill (20px tall, drawn at y+1) sits dead-center inside each 36px button.
        match self {
            Self::Dashboard => 31.0,
            Self::Downloads => 71.0,
            Self::DownloadDetails => 111.0,
            Self::Categories => 151.0,
            Self::QueueManager => 229.0,
            Self::Scheduler => 269.0,
            Self::VideoDownloader => 309.0,
            Self::BrowserIntegration => 349.0,
            Self::Settings => 427.0,
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "dashboard" => Some(Self::Dashboard),
            "downloads" => Some(Self::Downloads),
            "details" | "download-details" => Some(Self::DownloadDetails),
            "categories" => Some(Self::Categories),
            "queues" | "queue-manager" => Some(Self::QueueManager),
            "scheduler" => Some(Self::Scheduler),
            "video" | "video-downloader" => Some(Self::VideoDownloader),
            "browser" | "browser-integration" => Some(Self::BrowserIntegration),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
}

struct NavRailIndicator {
    y: f32,
}

impl<M> canvas::Program<M> for NavRailIndicator {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let glow = Path::rounded_rectangle(
            Point::new(-2.0, self.y - 1.0),
            Size::new(7.0, 24.0),
            3.0.into(),
        );
        frame.fill(&glow, iced::Color::from_rgba(0.133, 0.639, 0.722, 0.22));
        let pill = Path::rounded_rectangle(
            Point::new(0.0, self.y + 1.0),
            Size::new(3.0, 20.0),
            2.0.into(),
        );
        frame.fill(&pill, palette::ACCENT_CYAN);
        vec![frame.into_geometry()]
    }
}

pub fn sidebar<'a, M: Clone + 'a>(
    active: Screen,
    indicator_y: f32,
    download_count: usize,
    queue_count: usize,
    active_count: usize,
    total_speed_mbs: f32,
    on_nav: impl Fn(Screen) -> M + 'a,
) -> Element<'a, M> {
    let brand = row![
        icons::aurex_symbol(30.0),
        column![
            text("AUREX")
                .size(16.5)
                .font(typography::FONT_UI_BOLD)
                .color(palette::SILVER_HI),
            text("Beyond Downloading.")
                .size(10.5)
                .color(palette::TEXT_MUTED),
        ]
        .spacing(1),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let nav_item = |screen: Screen,
                    icon_fn: fn(f32, iced::Color) -> iced::widget::svg::Svg<'a, iced::Theme>,
                    badge: Option<usize>| {
        let is_active = active == screen;
        let icon_color = if is_active {
            palette::ACCENT_CYAN
        } else {
            palette::TEXT_MUTED
        };
        let mut r = row![
            icon_fn(15.5, icon_color),
            text(screen.title())
                .size(typography::SIZE_BODY - 0.5)
                .font(if is_active {
                    typography::FONT_UI_SEMIBOLD
                } else {
                    typography::FONT_UI
                })
                .line_height(1.0)
                .align_y(Alignment::Center),
            space::horizontal(),
        ]
        .spacing(11)
        .align_y(Alignment::Center);

        if let Some(count) = badge {
            r = r.push(
                container(
                    text(format!("{count}"))
                        .size(10.5)
                        .font(typography::FONT_MONO)
                        .line_height(1.0)
                        .align_y(Alignment::Center)
                        .color(if is_active {
                            palette::ACCENT_CYAN
                        } else {
                            palette::TEXT_SECONDARY
                        }),
                )
                .padding([2, 7])
                .style(styles::badge(
                    if is_active {
                        palette::ACCENT_SOFT
                    } else {
                        palette::BG_SURFACE_2
                    },
                    palette::TEXT_SECONDARY,
                )),
            );
        }

        button(
            container(r)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(36)
        .padding([0, 12])
        .style(styles::nav_button(is_active))
        .on_press(on_nav(screen))
    };

    let nav_group = |label: &'static str| {
        container(
            text(label)
                .size(typography::SIZE_OVERLINE)
                .font(typography::FONT_UI_SEMIBOLD)
                .color(palette::TEXT_MUTED),
        )
        .padding([0, 12])
        .height(20)
        .align_y(Alignment::Center)
    };

    let nav_list = column![
        nav_group("WORKSPACE"),
        nav_item(Screen::Dashboard, icons::dashboard, None),
        nav_item(Screen::Downloads, icons::download, Some(download_count)),
        nav_item(Screen::DownloadDetails, icons::activity, None),
        nav_item(Screen::Categories, icons::folder, None),
        space::vertical().height(10),
        nav_group("AUTOMATION & CAPTURE"),
        nav_item(Screen::QueueManager, icons::queue, Some(queue_count)),
        nav_item(Screen::Scheduler, icons::clock, None),
        nav_item(Screen::VideoDownloader, icons::video, None),
        nav_item(Screen::BrowserIntegration, icons::globe, None),
        space::vertical().height(10),
        nav_group("SYSTEM"),
        nav_item(Screen::Settings, icons::settings, None),
    ]
    .spacing(4);

    let rail = Canvas::new(NavRailIndicator { y: indicator_y })
        .width(8)
        .height(464);

    let nav_with_rail = stack![
        container(nav_list).padding([0, 0]),
        container(rail).padding([0, 0]),
    ];

    let footer = container(
        column![
            row![
                row![
                    container("")
                        .width(6)
                        .height(6)
                        .style(styles::dot(if active_count > 0 {
                            palette::STATUS_DONE
                        } else {
                            palette::TEXT_MUTED
                        })),
                    text("Engine Telemetry")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_SECONDARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                space::horizontal(),
                text("LIVE")
                    .size(9.5)
                    .font(typography::FONT_MONO)
                    .color(palette::TEXT_MUTED),
            ]
            .align_y(Alignment::Center),
            text(format!(
                "{:.1} MB/s",
                if total_speed_mbs.abs() < 0.05 {
                    0.0
                } else {
                    total_speed_mbs.max(0.0)
                }
            ))
            .size(16)
            .font(typography::FONT_MONO)
            .color(palette::SILVER_HI),
            progress_bar(0.0..=120.0, total_speed_mbs.clamp(0.0, 120.0))
                .girth(3.5)
                .length(Length::Fill)
                .style(styles::progress(palette::ACCENT_CYAN)),
            row![
                text(format!("{active_count} active"))
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_MUTED),
                space::horizontal(),
                text("8 seg / file")
                    .size(typography::SIZE_CAPTION)
                    .font(typography::FONT_MONO)
                    .color(palette::TEXT_MUTED),
            ],
        ]
        .spacing(8),
    )
    .padding([14, 14])
    .width(Length::Fill)
    .style(styles::card);

    let body = column![
        container(brand).padding([6, 10]),
        space::vertical().height(6),
        nav_with_rail,
        space::vertical(),
        footer,
    ]
    .spacing(12)
    .height(Length::Fill);

    container(body)
        .width(spacing::SIDEBAR_W)
        .height(Length::Fill)
        .padding([18, 12])
        .style(styles::sidebar)
        .into()
}
