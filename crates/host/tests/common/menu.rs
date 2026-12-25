use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::text::{Font, TextDirection};

pub fn pdf(rows: &[(&str, &str)], defect: &str, pages: usize) -> Vec<u8> {
    let font = Font::new(
        include_bytes!("../../assets/fonts/Roboto-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new();
    for page_number in 0..pages {
        let mut page = doc.start_page_with(PageSettings::from_wh(595.276, 841.89).unwrap());
        let mut surface = page.surface();
        if page_number == 0 {
            surface.draw_text(
                Point::from_xy(56.0, 90.0),
                font.clone(),
                34.0,
                "Menu",
                false,
                TextDirection::Auto,
            );
            for (i, (name, price)) in rows.iter().enumerate() {
                let y = if defect == "off_page" && i == 0 {
                    900.0
                } else {
                    130.0 + i as f32 * 30.0
                };
                if defect == "clip" && i == 0 {
                    let mut path = PathBuilder::new();
                    path.push_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0).unwrap());
                    surface.push_clip_path(&path.finish().unwrap(), &FillRule::NonZero);
                }
                if defect == "white" && i == 0 {
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(255, 255, 255).into(),
                        ..Default::default()
                    }));
                }
                surface.draw_text(
                    Point::from_xy(56.0, y),
                    font.clone(),
                    17.0,
                    name,
                    false,
                    TextDirection::Auto,
                );
                surface.draw_text(
                    Point::from_xy(440.0, y),
                    font.clone(),
                    17.0,
                    price,
                    false,
                    TextDirection::Auto,
                );
                if defect == "white" && i == 0 {
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(20, 36, 31).into(),
                        ..Default::default()
                    }));
                }
                if defect == "clip" && i == 0 {
                    surface.pop();
                }
                if defect == "covered" && i == 0 {
                    let mut path = PathBuilder::new();
                    path.push_rect(Rect::from_xywh(50.0, y - 25.0, 500.0, 30.0).unwrap());
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(255, 255, 255).into(),
                        ..Default::default()
                    }));
                    surface.draw_path(&path.finish().unwrap());
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(20, 36, 31).into(),
                        ..Default::default()
                    }));
                }
            }
        }
        surface.finish();
        page.finish();
    }
    doc.finish().unwrap()
}

/// A list with a title, one slice of rows to a page.
pub fn pages(pages: &[&[(&str, &str)]]) -> Vec<u8> {
    let font = Font::new(
        include_bytes!("../../assets/fonts/Roboto-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new();
    for (number, rows) in pages.iter().enumerate() {
        let mut page = doc.start_page_with(PageSettings::from_wh(595.276, 841.89).unwrap());
        let mut surface = page.surface();
        if number == 0 {
            surface.draw_text(
                Point::from_xy(56.0, 90.0),
                font.clone(),
                34.0,
                "Menu",
                false,
                TextDirection::Auto,
            );
        }
        for (i, (name, price)) in rows.iter().enumerate() {
            let y = if number == 0 { 130.0 } else { 70.0 } + i as f32 * 30.0;
            for (x, text) in [(56.0, name), (440.0, price)] {
                surface.draw_text(
                    Point::from_xy(x, y),
                    font.clone(),
                    17.0,
                    text,
                    false,
                    TextDirection::Auto,
                );
            }
        }
        surface.finish();
        page.finish();
    }
    doc.finish().unwrap()
}
