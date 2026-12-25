use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::{Font, TextDirection};
use sandy_core::work::menu::{PriceList, Rupiah, format_rupiah};

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/Roboto-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/fonts/Roboto-Medium.ttf");
const WIDTH: f32 = 595.276;
const HEIGHT: f32 = 841.89;
const MARGIN: f32 = 56.0;
/// Where the rows start under the title, on the first page.
const UNDER_TITLE: f32 = 130.0;
/// Where the rows end. The page number stands below.
const BOTTOM: f32 = HEIGHT - MARGIN;
const SMALLEST_SIZE: u8 = 11;
const FOOT_SIZE: f32 = 9.0;
/// From one line of a name to the next, in text sizes. Brackets and accents
/// reach past one size, and lines that touch read as hidden.
const LEADING: f32 = 1.25;

pub struct MenuDocument {
    pub title: String,
    pub language: String,
    pub list: PriceList,
    /// Printed as the last line, under the rows.
    pub total: Option<Rupiah>,
}

#[derive(Debug)]
pub enum MenuPdfError {
    UnsupportedCharacter(char),
    Font,
    Render,
}

/// Space between rows in multiples of the text size: airy at print size, tighter as the list grows.
fn row_gap(size: f32) -> f32 {
    0.45 + (size - 11.0) * 0.16
}

fn width(face: &rustybuzz::Face<'_>, text: &str, size: f32) -> f32 {
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    let shaped = rustybuzz::shape(face, &[], buffer);
    shaped
        .glyph_positions()
        .iter()
        .map(|p| p.x_advance as f32)
        .sum::<f32>()
        * size
        / face.units_per_em() as f32
}

/// The lines of a name, which put together give the name again. A line breaks
/// between words, and inside a word only when the word is wider than a line.
fn wrap<'a>(face: &rustybuzz::Face<'_>, name: &'a str, size: f32, available: f32) -> Vec<&'a str> {
    let fits = |text: &str| width(face, text.trim_end(), size) <= available;
    let mut lines = Vec::new();
    let mut rest = name;
    while !fits(rest) {
        let places = rest.char_indices().skip(1).map(|(at, _)| at);
        // Where a word starts, and only then between letters.
        let word = places
            .clone()
            .filter(|&at| {
                rest[..at].ends_with(char::is_whitespace)
                    && !rest[at..].starts_with(char::is_whitespace)
            })
            .take_while(|&at| fits(&rest[..at]))
            .last();
        let Some(at) = word.or_else(|| places.take_while(|&at| fits(&rest[..at])).last()) else {
            break;
        };
        lines.push(&rest[..at]);
        rest = &rest[at..];
    }
    lines.push(rest);
    lines
}

const TITLE_SIZE: f32 = 34.0;

fn title_fits(bold: &rustybuzz::Face<'_>, title: &str) -> bool {
    width(bold, title, TITLE_SIZE) <= WIDTH - MARGIN * 2.0
}

/// The title of a list made from a file: the person's own file name where the
/// page can carry it and the reader cannot take it for a price.
pub fn title_for(name: &str, language: &str) -> String {
    let stem: Vec<char> = name
        .rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .chars()
        .collect();
    let spaced: String = stem
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let letter = |at: Option<usize>| {
                at.and_then(|at| stem.get(at))
                    .is_some_and(|c| c.is_alphabetic())
            };
            if c == '_' || (c == '-' && letter(i.checked_sub(1)) && letter(Some(i + 1))) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut title = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(first) = title.chars().next() {
        title.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    let usable = !title.is_empty()
        && !title.to_lowercase().starts_with("rp")
        && title
            .chars()
            .all(|c| c.is_alphanumeric() || " -,.&()+".contains(c))
        && rustybuzz::Face::from_slice(BOLD, 0).is_some_and(|bold| {
            title.chars().all(|c| bold.glyph_index(c).is_some()) && title_fits(&bold, &title)
        });
    if usable {
        title
    } else if language == "id" {
        "Daftar".into()
    } else {
        "List".into()
    }
}

/// The lines the name takes beside its price.
fn name_lines<'a>(
    face: &rustybuzz::Face<'_>,
    name: &'a str,
    amount: Rupiah,
    size: f32,
) -> Vec<&'a str> {
    let price = width(face, &format_rupiah(amount), size);
    wrap(face, name, size, WIDTH - MARGIN * 2.0 - price - 24.0)
}

fn row_height(lines: &[&str], size: f32) -> f32 {
    size * ((lines.len() - 1) as f32 * LEADING + 1.0 + row_gap(size))
}

/// Where the rows of a page start: under the title, or at the top margin.
fn top(page: usize, size: f32) -> f32 {
    if page == 0 {
        UNDER_TITLE
    } else {
        MARGIN + size
    }
}

/// The first row of each page. A row is never split, and the total, which is
/// last, is never alone on its page.
fn page_starts(heights: &[f32], size: f32, with_total: bool) -> Vec<usize> {
    let mut starts = vec![0];
    let mut y = top(0, size);
    for (index, height) in heights.iter().enumerate() {
        if y + height > BOTTOM && starts.last() != Some(&index) {
            starts.push(index);
            y = top(1, size);
        }
        y += height;
    }
    if with_total
        && starts.len() > 1
        && let Some(last) = starts.last_mut()
        && *last + 1 == heights.len()
    {
        *last -= 1;
    }
    starts
}

/// The first name with a sign the page has no letter for.
pub fn unprintable(list: &PriceList) -> Option<&str> {
    let face = rustybuzz::Face::from_slice(REGULAR, 0)?;
    list.rows
        .iter()
        .map(|row| row.name.as_str())
        .find(|name| name.chars().any(|c| face.glyph_index(c).is_none()))
}

pub fn write_menu_pdf(menu: &MenuDocument) -> Result<Vec<u8>, MenuPdfError> {
    let face = rustybuzz::Face::from_slice(REGULAR, 0).ok_or(MenuPdfError::Font)?;
    let bold_face = rustybuzz::Face::from_slice(BOLD, 0).ok_or(MenuPdfError::Font)?;
    for (font, text) in std::iter::once((&bold_face, menu.title.as_str()))
        .chain(menu.list.rows.iter().map(|r| (&face, r.name.as_str())))
    {
        for c in text.chars() {
            if font.glyph_index(c).is_none() {
                return Err(MenuPdfError::UnsupportedCharacter(c));
            }
        }
    }
    // The rows, then the total, which is bold.
    let printed: Vec<(&str, Rupiah, bool)> = menu
        .list
        .rows
        .iter()
        .map(|row| (row.name.as_str(), row.amount, false))
        .chain(menu.total.map(|total| ("Total", total, true)))
        .collect();
    let faced = |strong: bool| if strong { &bold_face } else { &face };
    // A short list takes the largest print that keeps it on one page, a longer
    // one the smallest print.
    let laid = |size: u8| {
        let size = f32::from(size);
        let lines: Vec<Vec<&str>> = printed
            .iter()
            .map(|&(name, amount, strong)| name_lines(faced(strong), name, amount, size))
            .collect();
        let heights: Vec<f32> = lines.iter().map(|lines| row_height(lines, size)).collect();
        (size, lines, heights)
    };
    let (size, lines, heights) = (SMALLEST_SIZE + 1..=17)
        .rev()
        .map(laid)
        .find(|(_, _, heights)| UNDER_TITLE + heights.iter().sum::<f32>() <= BOTTOM)
        .unwrap_or_else(|| laid(SMALLEST_SIZE));
    let starts = page_starts(&heights, size, menu.total.is_some());
    let regular = Font::new(REGULAR.to_vec().into(), 0).ok_or(MenuPdfError::Font)?;
    let bold = Font::new(BOLD.to_vec().into(), 0).ok_or(MenuPdfError::Font)?;
    let mut doc = Document::new();
    doc.set_metadata(
        Metadata::new()
            .title(menu.title.clone())
            .language(menu.language.clone()),
    );
    let settings = PageSettings::from_wh(WIDTH, HEIGHT).ok_or(MenuPdfError::Render)?;
    let ink = || {
        Some(Fill {
            paint: rgb::Color::new(20, 36, 31).into(),
            ..Default::default()
        })
    };
    let gap = row_gap(size);
    for (number, &start) in starts.iter().enumerate() {
        let end = starts.get(number + 1).copied().unwrap_or(printed.len());
        let mut page = doc.start_page_with(settings.clone());
        let mut surface = page.surface();
        surface.set_fill(ink());
        if number == 0 {
            surface.draw_text(
                Point::from_xy(MARGIN, 90.0),
                bold.clone(),
                TITLE_SIZE,
                &menu.title,
                false,
                TextDirection::Auto,
            );
        }
        let mut y = top(number, size);
        for index in start..end {
            let (_, amount, strong) = printed[index];
            let lines = &lines[index];
            let price = format_rupiah(amount);
            let font = if strong { &bold } else { &regular };
            for (i, line) in lines.iter().enumerate() {
                surface.draw_text(
                    Point::from_xy(MARGIN, y + i as f32 * size * LEADING),
                    font.clone(),
                    size,
                    line,
                    false,
                    TextDirection::Auto,
                );
            }
            surface.draw_text(
                Point::from_xy(WIDTH - MARGIN - width(faced(strong), &price, size), y),
                font.clone(),
                size,
                &price,
                false,
                TextDirection::Auto,
            );
            let separator_y = y + size * ((lines.len() - 1) as f32 * LEADING + 0.25 + gap / 2.0);
            y += heights[index];
            // No line under the last row of a page.
            let mut path = PathBuilder::new();
            path.move_to(MARGIN, separator_y);
            path.line_to(WIDTH - MARGIN, separator_y);
            if let Some(path) = path.finish().filter(|_| index + 1 < end) {
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke {
                    paint: rgb::Color::new(184, 194, 188).into(),
                    width: 0.5,
                    ..Default::default()
                }));
                surface.draw_path(&path);
                surface.set_stroke(None);
                surface.set_fill(ink());
            }
        }
        if starts.len() > 1 {
            let foot = format!("{} / {}", number + 1, starts.len());
            surface.draw_text(
                Point::from_xy(
                    WIDTH - MARGIN - width(&face, &foot, FOOT_SIZE),
                    HEIGHT - MARGIN / 2.0,
                ),
                regular.clone(),
                FOOT_SIZE,
                &foot,
                false,
                TextDirection::Auto,
            );
        }
        surface.finish();
        page.finish();
    }
    doc.finish().map_err(|_| MenuPdfError::Render)
}
