//! Windows ends lines with two characters, the other systems with one.
//! Between devices it is always one.

/// The bytes for the clipboard: UTF-16 with a zero at the end.
pub fn pack(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() * 2 + 2);
    let mut last = '\0';
    let mut units = [0; 2];
    for character in text.chars() {
        if character == '\n' && last != '\r' {
            bytes.extend(u16::from(b'\r').to_le_bytes());
        }
        for unit in character.encode_utf16(&mut units) {
            bytes.extend(unit.to_le_bytes());
        }
        last = character;
    }
    bytes.extend([0, 0]);
    bytes
}

/// Up to the first zero. `None` when there is nothing before it.
pub fn unpack(bytes: &[u8]) -> Option<String> {
    let (units, _) = bytes.as_chunks::<2>();
    let units = units
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .take_while(|unit| *unit != 0);
    let text: String = char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    (!text.is_empty()).then(|| text.replace("\r\n", "\n"))
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
