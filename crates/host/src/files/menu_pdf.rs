use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::{Font, TextDirection};
use sandy_core::work::menu::{PriceList, Rupiah, format_rupiah};

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");
const WIDTH: f32 = 595.276;
const HEIGHT: f32 = 841.89;
const MARGIN: f32 = 56.0;
/// The height the rows may take under the title.
const ROOM: f32 = HEIGHT - MARGIN - 130.0;
const SMALLEST_SIZE: u8 = 11;

pub struct MenuDocument {
    pub title: String,
    pub language: String,
    pub list: PriceList,
    /// Printed as the last line, under the rows.
    pub total: Option<Rupiah>,
}

#[derive(Debug)]
pub enum MenuPdfError {
    TooManyRows,
    /// A name does not fit two lines, even in the smallest print.
    NameTooLong,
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

fn wrap(face: &rustybuzz::Face<'_>, name: &str, size: f32, available: f32) -> Option<Vec<String>> {
    if width(face, name, size) <= available {
        return Some(vec![name.to_owned()]);
    }
    let mut word_split = None;
    let mut character_split = None;
    for (idx, c) in name.char_indices().skip(1) {
        let left = &name[..idx];
        let right = &name[idx..];
        if width(face, left, size) <= available
            && width(face, right.trim_start(), size) <= available
        {
            character_split = Some(idx);
            if c.is_whitespace() {
                word_split = Some(idx);
            }
        }
    }
    if let Some(index) = word_split {
        let after = name[index..].trim_start();
        let whitespace_end = name.len() - after.len();
        return Some(vec![name[..whitespace_end].into(), after.into()]);
    }
    let index = character_split?;
    Some(vec![name[..index].into(), name[index..].into()])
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

/// The lines the name takes beside its price, or none when two are not enough.
fn name_lines(
    face: &rustybuzz::Face<'_>,
    name: &str,
    amount: Rupiah,
    size: f32,
) -> Option<Vec<String>> {
    let price = width(face, &format_rupiah(amount), size);
    wrap(face, name, size, WIDTH - MARGIN * 2.0 - price - 24.0)
}

fn row_height(lines: &[String], size: f32) -> f32 {
    size * (lines.len() as f32 + row_gap(size))
}

/// How many rows the page takes, when the list has more than that.
pub fn rows_that_fit(list: &PriceList) -> Option<usize> {
    let face = rustybuzz::Face::from_slice(REGULAR, 0)?;
    let size = f32::from(SMALLEST_SIZE);
    let mut height = 0.0;
    for (fits, row) in list.rows.iter().enumerate() {
        height += row_height(&name_lines(&face, &row.name, row.amount, size)?, size);
        if height > ROOM {
            return Some(fits);
        }
    }
    None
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
    if !title_fits(&bold_face, &menu.title) {
        return Err(MenuPdfError::TooManyRows);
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
    let mut chosen = None;
    let mut unwrapped = false;
    for size in (SMALLEST_SIZE..=17).rev() {
        let size = f32::from(size);
        let mut lines = Vec::new();
        unwrapped = false;
        for &(name, amount, strong) in &printed {
            let Some(wrapped) = name_lines(faced(strong), name, amount, size) else {
                unwrapped = true;
                break;
            };
            lines.push(wrapped);
        }
        let height: f32 = lines.iter().map(|l| row_height(l, size)).sum();
        if !unwrapped && height <= ROOM {
            chosen = Some((size, lines));
            break;
        }
    }
    let (size, lines) = chosen.ok_or(if unwrapped {
        MenuPdfError::NameTooLong
    } else {
        MenuPdfError::TooManyRows
    })?;
    let regular = Font::new(REGULAR.to_vec().into(), 0).ok_or(MenuPdfError::Font)?;
    let bold = Font::new(BOLD.to_vec().into(), 0).ok_or(MenuPdfError::Font)?;
    let mut doc = Document::new();
    doc.set_metadata(
        Metadata::new()
            .title(menu.title.clone())
            .language(menu.language.clone()),
    );
    let settings = PageSettings::from_wh(WIDTH, HEIGHT).ok_or(MenuPdfError::Render)?;
    let mut page = doc.start_page_with(settings);
    let mut surface = page.surface();
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(20, 36, 31).into(),
        ..Default::default()
    }));
    surface.draw_text(
        Point::from_xy(MARGIN, 90.0),
        bold.clone(),
        TITLE_SIZE,
        &menu.title,
        false,
        TextDirection::Auto,
    );
    let mut y = 130.0;
    let gap = row_gap(size);
    for (index, (&(_, amount, strong), lines)) in printed.iter().zip(lines).enumerate() {
        let price = format_rupiah(amount);
        let font = if strong { &bold } else { &regular };
        for (i, line) in lines.iter().enumerate() {
            surface.draw_text(
                Point::from_xy(MARGIN, y + i as f32 * size),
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
        let separator_y = y + size * (lines.len() as f32 - 0.75 + gap / 2.0);
        y += size * (lines.len() as f32 + gap);
        let mut path = PathBuilder::new();
        path.move_to(MARGIN, separator_y);
        path.line_to(WIDTH - MARGIN, separator_y);
        if let Some(path) = path.finish().filter(|_| index + 1 < printed.len()) {
            surface.set_fill(None);
            surface.set_stroke(Some(Stroke {
                paint: rgb::Color::new(184, 194, 188).into(),
                width: 0.5,
                ..Default::default()
            }));
            surface.draw_path(&path);
            surface.set_stroke(None);
            surface.set_fill(Some(Fill {
                paint: rgb::Color::new(20, 36, 31).into(),
                ..Default::default()
            }));
        }
    }
    surface.finish();
    page.finish();
    doc.finish().map_err(|_| MenuPdfError::Render)
}
