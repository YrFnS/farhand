use super::*;

fn header(bytes: &[u8], name: &str) -> usize {
    number(bytes, name).unwrap()
}

#[test]
fn the_numbers_point_at_the_right_bytes() {
    let html = "<b>مرحبا 🎉</b>";
    let bytes = pack(html);
    let at = |from, to| std::str::from_utf8(&bytes[header(&bytes, from)..header(&bytes, to)]);
    assert_eq!(at("StartFragment:", "EndFragment:"), Ok(html));
    let page = at("StartHTML:", "EndHTML:").unwrap();
    assert!(page.starts_with("<html>") && page.ends_with("</html>"));
    assert_eq!(header(&bytes, "EndHTML:"), bytes.len());
    assert!(bytes.starts_with(b"Version:0.9\r\nStartHTML:0000000105\r\n"));
}

#[test]
fn what_is_packed_comes_back() {
    for html in ["<i>x</i>", "plain", "<p>a</p>\r\n<p>ö</p>"] {
        assert_eq!(unpack(&pack(html)).as_deref(), Some(html));
    }
}

#[test]
fn a_whole_page_keeps_its_head_and_copies_its_body() {
    let page = "<HTML><head><style>b{}</style></head><BODY class='İ'><b>1</b></BODY></HTML>";
    let bytes = pack(page);
    assert_eq!(unpack(&bytes).as_deref(), Some("<b>1</b>"));
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("<style>b{}</style>"));
    assert_eq!(
        text.matches("<html").count() + text.matches("<HTML").count(),
        1
    );
}

/// As browsers write it, with a line that isn't in the documentation and
/// zeros behind it, because memory on the clipboard is rounded up.
#[test]
fn a_browsers_header_is_read() {
    let page = "<html><body>\r\n<!--StartFragment--><a>1</a><!--EndFragment-->\r\n</body></html>";
    let header = |n: [usize; 4]| {
        format!(
            "Version:0.9\r\nStartHTML:{:08}\r\nEndHTML:{:08}\r\nStartFragment:{:08}\r\n\
             EndFragment:{:08}\r\nSourceURL:https://example.com/?StartFragment:3\r\n",
            n[0], n[1], n[2], n[3]
        )
    };
    let base = header([0; 4]).len();
    let part = base + page.find("<a>").unwrap();
    let text = header([base, base + page.len(), part, part + 8]) + page + "\0\0junk";
    assert_eq!(unpack(text.as_bytes()).as_deref(), Some("<a>1</a>"));
}

#[test]
fn wrong_numbers_fall_back_to_the_marks_and_then_to_the_page() {
    let marked = "Version:0.9\r\nStartHTML:-1\r\nStartFragment:9999\r\nEndFragment:3\r\n\
                  <p>no</p><!--StartFragment-->yes<!--EndFragment-->";
    assert_eq!(unpack(marked.as_bytes()).as_deref(), Some("yes"));
    let bare = "Version:0.9\r\n<p>all</p>";
    assert_eq!(unpack(bare.as_bytes()).as_deref(), Some("<p>all</p>"));
    assert_eq!(
        unpack(b"<p>no header</p>").as_deref(),
        Some("<p>no header</p>")
    );
}

#[test]
fn nothing_is_nothing() {
    assert_eq!(unpack(b""), None);
    assert_eq!(unpack(b"Version:0.9\r\n"), None);
    assert_eq!(unpack(&pack("  ")), None);
}
