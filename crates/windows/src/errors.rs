use farhand_platform::Error;

/// What was being done, and what Windows says about it.
pub fn failed(doing: &str, why: &windows::core::Error) -> Error {
    Error::Failed(reason(doing, why))
}

/// The same for what worked before and stopped.
pub fn lost(doing: &str, why: &windows::core::Error) -> Error {
    Error::Lost(reason(doing, why))
}

pub fn reason(doing: &str, why: &windows::core::Error) -> String {
    let message = why.message();
    let message = message.trim_end_matches(['.', '\r', '\n', ' ']);
    if message.is_empty() {
        format!("{doing}: Windows error {}", why.code())
    } else {
        format!("{doing}: {message} ({})", why.code())
    }
}
