use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text};
use iced::widget::mouse_area;
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::motion::ease_out_cubic;
use crate::theme::{palette, typography};

struct SplashCanvas {
    progress: f32,
}

impl<M> canvas::Program<M> for SplashCanvas {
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
        let t = self.progress.clamp(0.0, 1.0);

        // Backdrop fade-out only during final 22% of splash
        let exit_alpha = if t > 0.78 {
            1.0 - ease_out_cubic((t - 0.78) / 0.22)
        } else {
            1.0
        };

        let bg = Path::rectangle(Point::ORIGIN, bounds.size());
        frame.fill(&bg, palette::with_alpha(palette::BG_VOID, exit_alpha));

        // Subtle architectural horizon hairline expanding from center
        let line_t = ease_out_cubic((t / 0.55).clamp(0.0, 1.0));
        let half_len = (bounds.width * 0.24) * line_t;
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.45;
        let rule = Path::line(
            Point::new(cx - half_len, cy + 72.0),
            Point::new(cx + half_len, cy + 72.0),
        );
        frame.stroke(
            &rule,
            Stroke::default()
                .with_width(1.0)
                .with_color(palette::with_alpha(
                    palette::BORDER_STRONG,
                    0.75 * exit_alpha,
                )),
        );

        // Geometric metallic AUREX A mark (scale + lift reveal)
        let mark_t = ease_out_cubic((t / 0.45).clamp(0.0, 1.0));
        let mark_alpha = mark_t * exit_alpha;
        let lift = (1.0 - mark_t) * 14.0;
        let s = 0.46 * (0.94 + 0.06 * mark_t);
        let ox = cx - 128.0 * s;
        let oy = cy - 118.0 * s - 28.0 + lift;

        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let left_pillar = canvas::path::Builder::new();
        let mut lb = left_pillar;
        lb.move_to(p(108.0, 26.0));
        lb.line_to(p(128.0, 26.0));
        lb.line_to(p(128.0, 78.0));
        lb.line_to(p(72.0, 224.0));
        lb.line_to(p(32.0, 224.0));
        lb.close();
        frame.fill(
            &lb.build(),
            palette::with_alpha(palette::SILVER_HI, mark_alpha),
        );

        let mut rb = canvas::path::Builder::new();
        rb.move_to(p(128.0, 26.0));
        rb.line_to(p(148.0, 26.0));
        rb.line_to(p(224.0, 224.0));
        rb.line_to(p(184.0, 224.0));
        rb.line_to(p(128.0, 78.0));
        rb.close();
        frame.fill(
            &rb.build(),
            palette::with_alpha(palette::SILVER_MID, mark_alpha),
        );

        // Chevron crossbar locks in slightly after pillars
        let chev_t = ease_out_cubic(((t - 0.16) / 0.36).clamp(0.0, 1.0));
        let chev_drop = (1.0 - chev_t) * -10.0;
        let mut cb = canvas::path::Builder::new();
        cb.move_to(p(92.0, 146.0 + chev_drop));
        cb.line_to(p(128.0, 166.0 + chev_drop));
        cb.line_to(p(164.0, 146.0 + chev_drop));
        cb.line_to(p(174.0, 172.0 + chev_drop));
        cb.line_to(p(128.0, 198.0 + chev_drop));
        cb.line_to(p(82.0, 172.0 + chev_drop));
        cb.close();
        frame.fill(
            &cb.build(),
            palette::with_alpha(palette::SILVER_HI, chev_t * exit_alpha),
        );

        // Subtle electric-cyan apex bar accent
        let bar_t = ease_out_cubic(((t - 0.28) / 0.35).clamp(0.0, 1.0));
        let bar_w = 56.0 * bar_t;
        let accent_bar = Path::rounded_rectangle(
            Point::new(cx - bar_w * 0.5, cy + 71.0),
            Size::new(bar_w.max(1.0), 2.5),
            2.0.into(),
        );
        frame.fill(
            &accent_bar,
            palette::with_alpha(palette::ACCENT_CYAN, 0.9 * exit_alpha * bar_t),
        );

        // Wordmark + tagline reveal
        let word_t = ease_out_cubic(((t - 0.24) / 0.36).clamp(0.0, 1.0));
        let word_alpha = word_t * exit_alpha;
        let word_lift = (1.0 - word_t) * 8.0;

        frame.fill_text(Text {
            content: "A U R E X".to_string(),
            position: Point::new(cx, cy + 36.0 + word_lift),
            color: palette::with_alpha(palette::SILVER_HI, word_alpha),
            size: 24.0.into(),
            font: typography::FONT_UI_BOLD,
            align_x: iced::alignment::Horizontal::Center.into(),
            ..Text::default()
        });

        let tag_t = ease_out_cubic(((t - 0.38) / 0.32).clamp(0.0, 1.0));
        frame.fill_text(Text {
            content: "BEYOND DOWNLOADING.".to_string(),
            position: Point::new(cx, cy + 92.0),
            color: palette::with_alpha(palette::TEXT_SECONDARY, tag_t * exit_alpha),
            size: 11.0.into(),
            font: typography::FONT_UI_SEMIBOLD,
            align_x: iced::alignment::Horizontal::Center.into(),
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn splash_overlay<'a, M: Clone + 'a>(progress: f32, on_skip: M) -> Element<'a, M> {
    let canvas_el = Canvas::new(SplashCanvas { progress })
        .width(Length::Fill)
        .height(Length::Fill);

    mouse_area(canvas_el).on_press(on_skip).into()
}
