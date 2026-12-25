use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use hayro_interpret::InterpreterSettings;

#[derive(Debug)]
pub enum InspectError {
    TooLarge,
    Invalid,
    Unsupported,
    Render,
}

/// The picture of one page, counted from one, twice the size of the page.
pub fn page_png(bytes: &[u8], number: u64) -> Result<Vec<u8>, InspectError> {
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

fn render(page: &Page<'_>) -> hayro::vello_cpu::Pixmap {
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
