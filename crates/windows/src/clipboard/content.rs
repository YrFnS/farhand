//! Between farhand's three kinds of content and Windows' many.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use farhand_platform::{Copied, Error, Result};
use farhand_proto::ClipboardContent;

use super::access::{DIB_V5, FILES, Item, Named, Open, TEXT};
use super::image::Image;
use super::{dib, files, html, text};

/// The bytes of a picture can be a hundred times those of its PNG file, so
/// they have a limit of their own: what the largest picture takes.
const MAX_PIXEL_BYTES: usize = 260 * 1024 * 1024;

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What was on the clipboard, as raw as it was, so that others can use it
/// again while farhand converts.
pub struct Raw {
    files: Option<Vec<u8>>,
    text: Option<Vec<u8>>,
    html: Option<Vec<u8>>,
    png: Option<Vec<u8>>,
    pixels: Option<Vec<u8>>,
}

impl Raw {
    pub fn read(open: &Open, named: &Named, limit: usize) -> Self {
        let files = open.take(FILES, limit);
        // Two bytes a character here, and at least one in the end.
        let text = open.take(TEXT, limit.saturating_mul(2).saturating_add(2));
        let html = open.take(named.html, limit);
        // Beside text a picture is only an image of that text, which office
        // programs offer with every copy and take long to draw.
        let picture = text.is_none();
        let png = picture.then(|| open.take(named.png, limit)).flatten();
        let pixels = open
            .pixels()
            .filter(|_| picture && png.is_none())
            .and_then(|format| open.take(format, MAX_PIXEL_BYTES));
        Self {
            files,
            text,
            html,
            png,
            pixels,
        }
    }

    /// Files stand for themselves. What comes with them is only their names.
    pub fn copied(self, limit: usize) -> Option<Copied> {
        if let Some(paths) = self.files.as_deref().and_then(files::unpack) {
            let paths = paths.iter().map(|path| OsString::from_wide(path).into());
            return Some(Copied::Files(paths.collect()));
        }
        let content = self.convert(limit);
        (!content.is_empty()).then_some(Copied::Content(content))
    }

    /// At most `limit` bytes. Text is what most people want, so the others
    /// give way to it.
    fn convert(self, limit: usize) -> ClipboardContent {
        let png = self.png.filter(|png| png.starts_with(PNG_START));
        let mut content = ClipboardContent {
            text: self.text.as_deref().and_then(text::unpack),
            html: self.html.as_deref().and_then(html::unpack),
            png: png.or_else(|| dib::read(&self.pixels?)?.to_png()),
        };
        if content.size() > limit {
            content.html = None;
        }
        if content.size() > limit {
            content.png = None;
        }
        if content.size() > limit {
            content.text = None;
        }
        content
    }
}

/// Everything Windows programs may want of it. Made before the clipboard is
/// opened, and all at once: promising to make it later would hang other
/// programs whenever farhand is busy.
pub fn items(content: &ClipboardContent, named: &Named) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    if let Some(text) = &content.text {
        items.push(Item::new(TEXT, &text::pack(text))?);
    }
    if let Some(html) = &content.html {
        items.push(Item::new(named.html, &html::pack(html))?);
    }
    if let Some(png) = &content.png {
        let image = Image::from_png(png)
            .ok_or_else(|| Error::Failed("the copied picture can't be read".into()))?;
        // The one that keeps its transparency goes first: programs take the
        // first kind they know.
        items.push(Item::new(named.png, png)?);
        items.push(Item::new(DIB_V5, &dib::write(&image))?);
    }
    Ok(items)
}

pub fn file_items(files: &[PathBuf]) -> Result<Vec<Item>> {
    let paths = files.iter().map(|file| file.as_os_str().encode_wide());
    let list = files::pack(paths.map(Iterator::collect));
    Ok(vec![Item::new(FILES, &list)?])
}
