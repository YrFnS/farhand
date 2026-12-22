use crate::reach::MOST_RELAYS;
use crate::util::MAX_NAME;
use crate::{Error, RelayMode, Result, Settings};

/// More pictures than this on their way only add delay.
pub(crate) const MAX_FRAMES_IN_FLIGHT: u8 = 8;

impl Settings {
    /// Whether the core can work with them. The error says which one is
    /// wrong, for the person who set it.
    pub(crate) fn check(&self) -> Result<()> {
        let no = |text: &str| Err(Error::BadSetting(String::from(text)));
        if self.device_name.trim().is_empty() {
            return no("this device needs a name");
        }
        if self.device_name.chars().count() > MAX_NAME {
            return no("the device's name can have at most 64 letters");
        }
        if !(10..=3600).contains(&self.pairing_seconds) {
            return no("a pairing code can work for 10 seconds to an hour");
        }
        if !(1..=600).contains(&self.approval_seconds) {
            return no("the wait for a yes can be 1 second to 10 minutes");
        }
        if !(1..=240).contains(&self.max_fps) {
            return no("the frame rate can be 1 to 240");
        }
        if self.min_kbps < 100 || self.min_kbps > self.max_kbps {
            return no("the lowest rate has to be at least 100 kbps and not above the highest");
        }
        if self.max_kbps > 1_000_000 {
            return no("the highest rate can be at most 1000 Mbps");
        }
        if self.codecs.is_empty() {
            return no("at least one video format has to be on");
        }
        if !(1..=MAX_FRAMES_IN_FLIGHT).contains(&self.frames_in_flight) {
            return no("the number of pictures on their way can be 1 to 8");
        }
        if self.clipboard_max_bytes > 256 * 1024 * 1024 {
            return no("a copy can be at most 256 MB");
        }
        match &self.relay {
            RelayMode::Off | RelayMode::Public => Ok(()),
            RelayMode::Own(urls) if urls.is_empty() => no("add the address of a relay"),
            RelayMode::Own(urls) if urls.len() > MOST_RELAYS => no("4 relays are the most"),
            RelayMode::Own(urls) => urls.iter().try_for_each(|url| relay_url(url).map(drop)),
        }
    }
}

pub(crate) fn relay_url(text: &str) -> Result<iroh::RelayUrl> {
    text.parse::<iroh::RelayUrl>()
        .ok()
        .filter(|url| matches!(url.scheme(), "https" | "http") && url.host_str().is_some())
        // Only the host and the port count. The rest is a mistake, and a
        // password in there would be told to every paired device.
        .filter(|url| url.path() == "/" && url.query().is_none() && url.fragment().is_none())
        .filter(|url| url.username().is_empty() && url.password().is_none())
        .ok_or_else(|| {
            Error::BadSetting(format!(
                "\"{text}\" isn't a relay's address, which looks like https://relay.example.org"
            ))
        })
}

#[cfg(test)]
#[path = "settings_check_tests.rs"]
mod tests;
