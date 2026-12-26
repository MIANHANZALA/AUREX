use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

use crate::theme::palette;

pub struct SpeedChart {
    pub values: Vec<f32>,
    pub max_val: f32,
    pub stroke_color: Color,
    pub show_peak_dot: bool,
    pub reveal_t: f32,
    pub pulse_phase: f32,
}

impl<M> canvas::Program<M> for SpeedChart {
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
        let pad_l = 36.0;
        let pad_r = 12.0;
        let pad_t = 12.0;
        let pad_b = 22.0;
        let plot_w = (bounds.width - pad_l - pad_r).max(12.0);
        let plot_h = (bounds.height - pad_t - pad_b).max(12.0);
        let max_v = self.max_val.max(1.0);

        // Subtle horizontal gridlines
        for step in 0..=4 {
            let frac = step as f32 / 4.0;
            let y = pad_t + plot_h * (1.0 - frac);
            let grid_line = Path::line(Point::new(pad_l, y), Point::new(pad_l + plot_w, y));
            frame.stroke(
                &grid_line,
                Stroke::default()
                    .with_width(1.0)
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.045)),
            );
            frame.fill_text(Text {
                content: format!("{:.0}", max_v * frac),
                position: Point::new(2.0, y - 6.0),
                color: palette::TEXT_MUTED,
                size: 10.0.into(),
                font: iced::Font::MONOSPACE,
                ..Text::default()
            });
        }

        if self.values.len() >= 2 {
            let step_x = plot_w / (self.values.len() - 1) as f32;
            let mut pts: Vec<Point> = self
                .values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = pad_l + i as f32 * step_x;
                    let norm = (v / max_v).clamp(0.0, 1.0);
                    Point::new(x, pad_t + plot_h * (1.0 - norm))
                })
                .collect();
            if self.reveal_t < 0.999 {
                let visible = (pts.len().saturating_sub(1) as f32 * self.reveal_t.clamp(0.0, 1.0))
                    as usize
                    + 1;
                pts.truncate(visible.max(2).min(pts.len()));
            }

            // Peak reference subtle line
            if let Some(peak) = self
                .values
                .iter()
                .copied()
                .reduce(f32::max)
                .filter(|p| *p > 1.0)
            {
                let py = pad_t + plot_h * (1.0 - (peak / max_v).clamp(0.0, 1.0));
                let peak_line = Path::line(Point::new(pad_l, py), Point::new(pad_l + plot_w, py));
                frame.stroke(
                    &peak_line,
                    Stroke::default()
                        .with_width(1.0)
                        .with_color(palette::with_alpha(palette::ACCENT_CYAN, 0.16)),
                );
            }

            // Smooth midpoint quadratic curve
            let mut line_builder = canvas::path::Builder::new();
            let mut area_builder = canvas::path::Builder::new();
            line_builder.move_to(pts[0]);
            area_builder.move_to(Point::new(pts[0].x, pad_t + plot_h));
            area_builder.line_to(pts[0]);

            for pair in pts.windows(2) {
                let p0 = pair[0];
                let p1 = pair[1];
                let mid = Point::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
                line_builder.quadratic_curve_to(p0, mid);
                area_builder.quadratic_curve_to(p0, mid);
            }
            if let Some(last) = pts.last() {
                line_builder.line_to(*last);
                area_builder.line_to(*last);
                area_builder.line_to(Point::new(last.x, pad_t + plot_h));
            }
            area_builder.close();

            let gradient = canvas::Gradient::Linear(
                canvas::gradient::Linear::new(
                    Point::new(0.0, pad_t),
                    Point::new(0.0, pad_t + plot_h),
                )
                .add_stop(0.0, palette::with_alpha(self.stroke_color, 0.24))
                .add_stop(0.65, palette::with_alpha(palette::ACCENT_TEAL, 0.06))
                .add_stop(1.0, palette::with_alpha(self.stroke_color, 0.0)),
            );

            frame.fill(&area_builder.build(), gradient);
            frame.stroke(
                &line_builder.build(),
                Stroke::default()
                    .with_width(2.0)
                    .with_color(self.stroke_color),
            );

            // Live leading-edge telemetry dot
            if self.show_peak_dot
                && let Some(last) = pts.last()
            {
                let pulse = (self.pulse_phase * std::f32::consts::TAU)
                    .sin()
                    .mul_add(0.5, 0.5);
                let halo = Path::circle(*last, 6.0 + pulse * 3.0);
                frame.fill(
                    &halo,
                    palette::with_alpha(self.stroke_color, 0.12 + pulse * 0.12),
                );
                let dot = Path::circle(*last, 3.0);
                frame.fill(&dot, palette::SILVER_HI);
            }
        }

        frame.fill_text(Text {
            content: "-60s".to_string(),
            position: Point::new(pad_l, bounds.height - 13.0),
            color: palette::TEXT_MUTED,
            size: 10.0.into(),
            font: iced::Font::MONOSPACE,
            ..Text::default()
        });
        frame.fill_text(Text {
            content: "Now (MB/s)".to_string(),
            position: Point::new((pad_l + plot_w - 66.0).max(pad_l), bounds.height - 13.0),
            color: palette::TEXT_MUTED,
            size: 10.0.into(),
            font: iced::Font::MONOSPACE,
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn speed_chart<'a, M: 'a>(
    values: Vec<f32>,
    max_val: f32,
    height: f32,
    reveal_t: f32,
    pulse_phase: f32,
) -> Element<'a, M> {
    Canvas::new(SpeedChart {
        values,
        max_val,
        stroke_color: palette::ACCENT_CYAN,
        show_peak_dot: true,
        reveal_t,
        pulse_phase,
    })
    .width(Length::Fill)
    .height(height)
    .into()
}

pub struct SpinnerCanvas {
    pub angle: f32,
    pub color: Color,
}

impl<M> canvas::Program<M> for SpinnerCanvas {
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
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = (bounds.width.min(bounds.height) * 0.5 - 2.0).max(4.0);

        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_width(2.0)
                .with_color(palette::with_alpha(self.color, 0.22)),
        );

        let mut arc = canvas::path::Builder::new();
        arc.arc(canvas::path::Arc {
            center,
            radius,
            start_angle: iced::Radians(self.angle),
            end_angle: iced::Radians(self.angle + 1.9),
        });
        frame.stroke(
            &arc.build(),
            Stroke::default().with_width(2.2).with_color(self.color),
        );

        vec![frame.into_geometry()]
    }
}

pub fn spinner<'a, M: 'a>(angle: f32, size: f32, color: Color) -> Element<'a, M> {
    Canvas::new(SpinnerCanvas { angle, color })
        .width(size)
        .height(size)
        .into()
}

pub struct VideoPreviewArt;

impl<M> canvas::Program<M> for VideoPreviewArt {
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
        let bg = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 10.0.into());
        let grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::ORIGIN, Point::new(bounds.width, bounds.height))
                .add_stop(0.0, Color::from_rgb(0.047, 0.082, 0.133))
                .add_stop(0.55, Color::from_rgb(0.039, 0.055, 0.086))
                .add_stop(1.0, Color::from_rgb(0.024, 0.035, 0.055)),
        );
        frame.fill(&bg, grad);

        // Subtle geometric precision rings
        let c = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        for r in [28.0, 52.0, 82.0] {
            let ring = Path::circle(c, r);
            frame.stroke(
                &ring,
                Stroke::default()
                    .with_width(1.0)
                    .with_color(palette::with_alpha(palette::ACCENT_CYAN, 0.12)),
            );
        }

        // Play triangle
        let mut tri = canvas::path::Builder::new();
        tri.move_to(Point::new(c.x - 8.0, c.y - 12.0));
        tri.line_to(Point::new(c.x + 14.0, c.y));
        tri.line_to(Point::new(c.x - 8.0, c.y + 12.0));
        tri.close();
        frame.fill(&tri.build(), palette::SILVER_HI);

        frame.fill_text(Text {
            content: "4K HDR · 60 FPS".to_string(),
            position: Point::new(12.0, bounds.height - 22.0),
            color: palette::ACCENT_CYAN,
            size: 10.0.into(),
            font: iced::Font::MONOSPACE,
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn video_preview_art<'a, M: 'a>() -> Element<'a, M> {
    Canvas::new(VideoPreviewArt).width(248).height(140).into()
}
