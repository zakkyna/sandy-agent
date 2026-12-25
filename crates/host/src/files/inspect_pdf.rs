use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::util::TransformExt;
use hayro::kurbo::{BezPath, Rect, Shape};
use hayro::vello_cpu::Pixmap;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, Paint, SoftMask, interpret_page,
};
use sandy_core::work::menu::{ObservedRow, ObservedTitle};

#[derive(Debug)]
pub enum InspectError {
    TooLarge,
    Invalid,
    Unsupported,
    Render,
}

pub struct ObservedDocument {
    pub page_count: usize,
    /// Pages that carry no row.
    pub bare_pages: usize,
    /// The size of the first page.
    pub page_size: (f32, f32),
    pub title: Option<ObservedTitle>,
    pub rows: Vec<ObservedRow>,
    /// Where the amount of each row stands, when it has one.
    pub amount_bounds: Vec<Option<[f32; 4]>>,
    /// The page each row stands on, counted from one.
    pub row_pages: Vec<usize>,
    pub png: Vec<u8>,
}

struct Fragment {
    text: String,
    bounds: Rect,
    visible: bool,
}
#[derive(Default)]
struct Extractor {
    fragments: Vec<Fragment>,
    clips: Vec<BezPath>,
    painted: Vec<Rect>,
    has_image: bool,
}

impl Device<'_> for Extractor {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        let mut bounds = (props.transform * path.clone()).bounding_box();
        if let DrawMode::Stroke(stroke) | DrawMode::FillAndStroke(_, stroke) = mode {
            let matrix = props.transform.as_coeffs();
            let scale = matrix[0].hypot(matrix[1]).max(matrix[2].hypot(matrix[3]));
            let padding = f64::from(stroke.line_width) * scale / 2.0;
            bounds = bounds.inflate(padding, padding);
        }
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return;
        }
        for fragment in &mut self.fragments {
            if bounds.overlaps(fragment.bounds) {
                fragment.visible = false;
            }
        }
        self.painted.push(bounds);
    }
    fn push_clip_path(&mut self, clip: &ClipPath) {
        self.clips.push(clip.path.clone());
    }
    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
        if opacity < 1.0 || mask.is_some() {
            self.clips.push(BezPath::new());
        } else {
            self.clips
                .push(Rect::new(-1.0e9, -1.0e9, 1.0e9, 1.0e9).to_path(0.1));
        }
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, mode: &DrawMode) {
        let mut text = String::new();
        let mut bounds: Option<Rect> = None;
        let mut visible = !matches!(mode, DrawMode::Invisible) && props.soft_mask.is_none();
        match &props.paint {
            Paint::Color(color) => {
                let rgba = color.to_rgba().to_rgba8();
                if rgba[3] == 0 || rgba[..3].iter().all(|c| *c >= 245) {
                    visible = false;
                }
            }
            Paint::Pattern(_) => visible = false,
        }
        for glyph in run.glyphs() {
            match glyph.as_unicode() {
                Some(BfString::Char(c)) => text.push(c),
                Some(BfString::String(s)) => text.push_str(&s),
                None => {
                    text.push('\u{fffd}');
                    visible = false;
                }
            }
            match &**glyph {
                Glyph::Outline(outline) => {
                    let path = props.transform * glyph.transform() * outline.outline();
                    let bbox = path.bounding_box();
                    if bbox.width() > 0.0 && bbox.height() > 0.0 {
                        for clip in &self.clips {
                            for p in [
                                bbox.origin(),
                                (bbox.x1, bbox.y0).into(),
                                (bbox.x0, bbox.y1).into(),
                                (bbox.x1, bbox.y1).into(),
                            ] {
                                if !clip.contains(p) {
                                    visible = false;
                                }
                            }
                        }
                        bounds = Some(bounds.map_or(bbox, |b| b.union(bbox)));
                    }
                }
                Glyph::Type3(_) => visible = false,
            }
        }
        if let Some(bounds) = bounds {
            visible &= !self.has_image && !self.painted.iter().any(|p| p.overlaps(bounds));
            for prior in &mut self.fragments {
                if prior.bounds.overlaps(bounds) {
                    prior.visible = false;
                    visible = false;
                }
            }
            self.fragments.push(Fragment {
                text,
                bounds,
                visible,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {
        self.has_image = true;
        for f in &mut self.fragments {
            f.visible = false;
        }
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn pop_transparency_group(&mut self) {
        self.clips.pop();
    }
}

pub fn inspect_pdf(bytes: &[u8]) -> Result<ObservedDocument, InspectError> {
    guarded(bytes, || inspect(bytes))
}

/// The picture of one page, counted from one, at the scale the checks look at.
pub(crate) fn page_png(bytes: &[u8], number: u64) -> Result<Vec<u8>, InspectError> {
    guarded(bytes, || {
        let pdf = Pdf::new(bytes.to_vec()).map_err(|_| InspectError::Invalid)?;
        let page = usize::try_from(number)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| pdf.pages().get(index))
            .ok_or(InspectError::Invalid)?;
        dimensions(page)?;
        render(page).into_png().map_err(|_| InspectError::Render)
    })
}

fn corners(bounds: Rect) -> [f32; 4] {
    [
        bounds.x0 as f32,
        bounds.y0 as f32,
        bounds.x1 as f32,
        bounds.y1 as f32,
    ]
}

fn guarded<T>(
    bytes: &[u8],
    read: impl FnOnce() -> Result<T, InspectError> + std::panic::UnwindSafe,
) -> Result<T, InspectError> {
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(InspectError::TooLarge);
    }
    std::panic::catch_unwind(read).unwrap_or(Err(InspectError::Invalid))
}

fn dimensions(page: &Page<'_>) -> Result<(f32, f32), InspectError> {
    let (width, height) = page.render_dimensions();
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || width > 2000.0
        || height > 2000.0
    {
        return Err(InspectError::Unsupported);
    }
    Ok((width, height))
}

fn render(page: &Page<'_>) -> Pixmap {
    hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: 2.0,
            y_scale: 2.0,
            bg_color: WHITE,
        },
    )
}

/// The text of one page, top to bottom, with what cannot be seen marked so,
/// and the picture it was seen in.
fn read_page(pdf: &Pdf, page: &Page<'_>) -> Result<(Vec<Fragment>, Pixmap), InspectError> {
    let (width, height) = dimensions(page)?;
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, width as f64, height as f64),
        &cache,
        pdf.xref(),
        InterpreterSettings::default(),
    );
    let mut extractor = Extractor::default();
    interpret_page(page, &mut ctx, &mut extractor);
    let pixmap = render(page);
    let pix = pixmap.data_as_u8_slice();
    let stride = pixmap.width() as usize;
    let canvas = Rect::new(0.0, 0.0, width as f64, height as f64);
    for f in &mut extractor.fragments {
        let b = f.bounds;
        if b.x0 < canvas.x0 || b.y0 < canvas.y0 || b.x1 > canvas.x1 || b.y1 > canvas.y1 {
            f.visible = false;
            continue;
        }
        let mut ink = false;
        for y in (b.y0 * 2.0).floor().max(0.0) as usize
            ..(b.y1 * 2.0).ceil().min(pixmap.height() as f64) as usize
        {
            for x in (b.x0 * 2.0).floor().max(0.0) as usize
                ..(b.x1 * 2.0).ceil().min(stride as f64) as usize
            {
                let i = (y * stride + x) * 4;
                if pix[i] < 245 || pix[i + 1] < 245 || pix[i + 2] < 245 {
                    ink = true;
                    break;
                }
            }
            if ink {
                break;
            }
        }
        f.visible &= ink;
    }
    extractor.fragments.sort_by(|a, b| {
        a.bounds
            .y0
            .total_cmp(&b.bounds.y0)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    Ok((extractor.fragments, pixmap))
}

fn inspect(bytes: &[u8]) -> Result<ObservedDocument, InspectError> {
    let pdf = Pdf::new(bytes.to_vec()).map_err(|_| InspectError::Invalid)?;
    let pages = pdf.pages();
    let count = pages.len();
    if count == 0 {
        return Err(InspectError::Invalid);
    }
    let page_size = dimensions(&pages[0])?;
    let mut title: Option<ObservedTitle> = None;
    let mut rows: Vec<ObservedRow> = Vec::new();
    let mut amount_bounds = Vec::new();
    let mut row_pages = Vec::new();
    let mut bare_pages = 0;
    let mut first = None;
    for (index, page) in pages.iter().enumerate() {
        let (mut fragments, pixmap) = read_page(&pdf, page)?;
        // A list of more than one page numbers each at its foot. A number that
        // does not fit its place stays, and is read as a row.
        if count > 1 {
            let foot = format!("{} / {count}", index + 1);
            let bottom = f64::from(page.render_dimensions().1 - 56.0);
            fragments.retain(|f| !(f.visible && f.bounds.y0 > bottom && f.text == foot));
        }
        let mut prices = Vec::new();
        let mut names = Vec::new();

        for fragment in fragments {
            // Every line of a name starts at the left margin, also one that
            // starts with "Rp". A price never does.
            if fragment.text.starts_with("Rp") && fragment.bounds.x0 > 70.0 {
                prices.push(fragment);
            } else if index > 0 || fragment.bounds.y0 > 105.0 {
                names.push(fragment);
            } else if let Some(title) = &mut title {
                title.text.push_str(&fragment.text);
                title.visible &= fragment.visible;
            } else {
                title = Some(ObservedTitle {
                    text: fragment.text,
                    visible: fragment.visible,
                });
            }
        }
        let above = rows.len();
        read_rows(names, prices, &mut rows, &mut amount_bounds);
        bare_pages += usize::from(rows.len() == above);
        row_pages.resize(rows.len(), index + 1);
        if index == 0 {
            first = Some(pixmap);
        }
    }
    let png = first
        .ok_or(InspectError::Invalid)?
        .into_png()
        .map_err(|_| InspectError::Render)?;
    Ok(ObservedDocument {
        page_count: count,
        bare_pages,
        page_size,
        title,
        rows,
        amount_bounds,
        row_pages,
        png,
    })
}

/// Puts each name of a page beside its price.
fn read_rows(
    names: Vec<Fragment>,
    mut prices: Vec<Fragment>,
    rows: &mut Vec<ObservedRow>,
    amount_bounds: &mut Vec<Option<[f32; 4]>>,
) {
    let above = rows.len();
    let mut previous_y = 0.0;
    for name in names {
        let match_index = prices
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let delta = (p.bounds.y0 - name.bounds.y0).abs();
                (delta < 7.0).then_some((i, delta))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        if match_index.is_none() && rows.len() > above && name.bounds.y0 - previous_y < 34.0 {
            if let Some(row) = rows.last_mut() {
                row.name.push_str(&name.text);
                row.bounds[2] = row.bounds[2].max(name.bounds.x1 as f32);
                row.bounds[3] = row.bounds[3].max(name.bounds.y1 as f32);
                row.visible &= name.visible;
            }
        } else {
            let (amount, visible, x1, y1) = if let Some(index) = match_index {
                let p = prices.remove(index);
                amount_bounds.push(Some(corners(p.bounds)));
                (p.text, p.visible, p.bounds.x1, p.bounds.y1)
            } else {
                amount_bounds.push(None);
                (String::new(), false, name.bounds.x1, name.bounds.y1)
            };
            rows.push(ObservedRow {
                name: name.text,
                amount,
                bounds: [
                    name.bounds.x0 as f32,
                    name.bounds.y0 as f32,
                    x1.max(name.bounds.x1) as f32,
                    y1.max(name.bounds.y1) as f32,
                ],
                visible: name.visible && visible,
            });
        }
        previous_y = name.bounds.y0;
    }
    for price in prices {
        amount_bounds.push(Some(corners(price.bounds)));
        rows.push(ObservedRow {
            name: String::new(),
            amount: price.text,
            bounds: corners(price.bounds),
            visible: false,
        });
    }
}
