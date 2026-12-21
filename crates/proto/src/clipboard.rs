use serde::{Deserialize, Serialize};

/// Everything one copy put on the clipboard, in the forms farhand carries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardContent {
    pub text: Option<String>,
    pub html: Option<String>,
    /// A picture, as a PNG file.
    pub png: Option<Vec<u8>>,
}

impl ClipboardContent {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.html.is_none() && self.png.is_none()
    }

    pub fn size(&self) -> usize {
        let text = |t: &Option<String>| t.as_ref().map_or(0, String::len);
        text(&self.text) + text(&self.html) + self.png.as_ref().map_or(0, Vec::len)
    }
}
