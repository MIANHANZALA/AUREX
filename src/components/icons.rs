use iced::widget::svg::{self, Handle, Svg};
use iced::{Color, Theme};

pub fn aurex_symbol<'a>(size: f32) -> Svg<'a, Theme> {
    let bytes = include_bytes!("../../assets/brand/aurex-symbol.svg");
    Svg::new(Handle::from_memory(bytes.as_slice()))
        .width(size)
        .height(size)
}

fn tinted_icon<'a>(data: &'static [u8], size: f32, color: Color) -> Svg<'a, Theme> {
    Svg::new(Handle::from_memory(data))
        .width(size)
        .height(size)
        .style(move |_theme, _status| svg::Style { color: Some(color) })
}

pub fn dashboard<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>"#,
        size,
        color,
    )
}

pub fn download<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M12 3v12m0 0-4-4m4 4 4-4M4 19h16"/></svg>"#,
        size,
        color,
    )
}

pub fn activity<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M3 12h4l3-7 4 14 3-7h4"/></svg>"#,
        size,
        color,
    )
}

pub fn folder<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"/></svg>"#,
        size,
        color,
    )
}

pub fn queue<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M4 6h16M4 12h16M4 18h10"/></svg>"#,
        size,
        color,
    )
}

pub fn clock<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>"#,
        size,
        color,
    )
}

pub fn video<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><rect x="3" y="5" width="14" height="14" rx="2"/><path d="m17 9 4-2v10l-4-2"/></svg>"#,
        size,
        color,
    )
}

pub fn globe<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>"#,
        size,
        color,
    )
}

pub fn settings<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.93 4.93l2.12 2.12M16.95 16.95l2.12 2.12M2 12h3M19 12h3M4.93 19.07l2.12-2.12M16.95 7.05l2.12-2.12"/></svg>"#,
        size,
        color,
    )
}

pub fn check<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2"><path d="m5 12 4 4L19 6"/></svg>"#,
        size,
        color,
    )
}

pub fn search<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>"#,
        size,
        color,
    )
}

pub fn plus<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2"><path d="M12 5v14M5 12h14"/></svg>"#,
        size,
        color,
    )
}

pub fn pause<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.1"><path d="M9 6v12M15 6v12"/></svg>"#,
        size,
        color,
    )
}

pub fn music<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>"#,
        size,
        color,
    )
}

pub fn archive<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v11a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8M10 12h4"/></svg>"#,
        size,
        color,
    )
}

pub fn doc<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    tinted_icon(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.9"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6M8 13h8M8 17h5"/></svg>"#,
        size,
        color,
    )
}

pub fn category_icon<'a>(cat: &str, size: f32, color: Color) -> Svg<'a, Theme> {
    match cat {
        "Videos" => video(size, color),
        "Music" => music(size, color),
        "Archives" => archive(size, color),
        "Documents" => doc(size, color),
        _ => download(size, color),
    }
}
