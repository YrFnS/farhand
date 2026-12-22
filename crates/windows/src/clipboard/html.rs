//! "HTML Format", the only form Windows programs exchange HTML in: UTF-8,
//! behind a few lines that say at which bytes the page and the copied part
//! of it begin and end.

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

/// The bytes for the clipboard. The copied part is all of `html`, or what is
/// in its body when it is a whole page, which then stays around it.
pub fn pack(html: &str) -> Vec<u8> {
    let (before, part, after) =
        body(html).unwrap_or(("<html>\r\n<body>\r\n", html, "\r\n</body>\r\n</html>"));
    // The numbers are filled up with zeros, so the header has one length.
    let header = |numbers: [usize; 4]| {
        let [page, page_end, part, part_end] = numbers;
        format!(
            "Version:0.9\r\nStartHTML:{page:010}\r\nEndHTML:{page_end:010}\r\n\
             StartFragment:{part:010}\r\nEndFragment:{part_end:010}\r\n"
        )
    };
    let page = header([0; 4]).len();
    let start = page + before.len() + START.len();
    let end = start + part.len();
    let page_end = end + END.len() + after.len();
    let header = header([page, page_end, start, end]);
    [&header, before, START, part, END, after]
        .concat()
        .into_bytes()
}

/// A whole page as what is before its body's content, the content and what
/// is after it.
fn body(html: &str) -> Option<(&str, &str, &str)> {
    // Lower-casing only ASCII keeps every byte where it is.
    let lower = html.to_ascii_lowercase();
    let tag = lower.find("<body")?;
    let start = tag + lower[tag..].find('>')? + 1;
    let end = start + lower[start..].rfind("</body")?;
    Some((&html[..start], &html[start..end], &html[end..]))
}

/// The copied part of what a program put on the clipboard. Programs get the
/// numbers wrong, so when they make no sense the marks in the page count,
/// and then the whole page. `None` when there is nothing in it.
pub fn unpack(bytes: &[u8]) -> Option<String> {
    let bytes = match bytes.iter().position(|byte| *byte == 0) {
        Some(end) => &bytes[..end],
        None => bytes,
    };
    let slice = |from: &str, to: &str| {
        let (from, to) = (number(bytes, from)?, number(bytes, to)?);
        // Not below the header's own length: some write 0 for "not known".
        bytes.get(from..to).filter(|_| from >= "Version:".len())
    };
    let marked = || {
        let start = find(bytes, START.as_bytes())? + START.len();
        let end = find(&bytes[start..], END.as_bytes())?;
        bytes.get(start..start + end)
    };
    let page = || {
        let start = find(bytes, b"<")?;
        bytes.get(start..)
    };
    let part = slice("StartFragment:", "EndFragment:")
        .or_else(marked)
        .or_else(|| slice("StartHTML:", "EndHTML:"))
        .or_else(page)?;
    let text = String::from_utf8_lossy(part).into_owned();
    (!text.trim().is_empty()).then_some(text)
}

/// The number after `name` in the header, which ends where the page begins.
fn number(bytes: &[u8], name: &str) -> Option<usize> {
    let header = &bytes[..find(bytes, b"<").unwrap_or(bytes.len())];
    let at = find(header, name.as_bytes())? + name.len();
    let line = header[at..].split(|byte| b"\r\n".contains(byte)).next()?;
    std::str::from_utf8(line).ok()?.trim().parse().ok()
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|part| part == what)
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
