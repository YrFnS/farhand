use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A device's public key. It is the device's address and its identity: nobody
/// can answer for it without the private key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a device id is 64 hexadecimal digits")]
pub struct ParseDeviceIdError;

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({self})")
    }
}

impl FromStr for DeviceId {
    type Err = ParseDeviceIdError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let digits = text.as_bytes();
        if digits.len() != 64 {
            return Err(ParseDeviceIdError);
        }
        let mut id = [0; 32];
        for (byte, [high, low]) in id.iter_mut().zip(digits.as_chunks().0) {
            let high = char::from(*high).to_digit(16).ok_or(ParseDeviceIdError)?;
            let low = char::from(*low).to_digit(16).ok_or(ParseDeviceIdError)?;
            *byte = u8::try_from(high * 16 + low).map_err(|_| ParseDeviceIdError)?;
        }
        Ok(Self(id))
    }
}

/// Text in files people read, bytes on the wire.
impl Serialize for DeviceId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.collect_str(self)
        } else {
            self.0.serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for DeviceId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            let text = String::deserialize(deserializer)?;
            text.parse().map_err(serde::de::Error::custom)
        } else {
            <[u8; 32]>::deserialize(deserializer).map(Self)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    Windows,
    Linux,
    Android,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// What its owner calls it.
    pub name: String,
    pub platform: Platform,
    pub app_version: String,
}

/// What a paired device may do here. The host checks each one before it acts;
/// a viewer's own word never counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rights {
    pub view: bool,
    pub control: bool,
    pub clipboard: bool,
    pub files: bool,
    /// Connect while nobody is here to say yes.
    pub unattended: bool,
    /// Look through all files here and fetch some. A list that an older
    /// farhand saved doesn't have it.
    #[serde(default)]
    pub browse: bool,
}

impl Rights {
    pub const NONE: Self = Self {
        view: false,
        control: false,
        clipboard: false,
        files: false,
        unattended: false,
        browse: false,
    };
    pub const ALL: Self = Self {
        view: true,
        control: true,
        clipboard: true,
        files: true,
        unattended: true,
        browse: true,
    };
    /// What a device may do that was just paired, until its owner says
    /// otherwise. All files are a thing to give knowingly.
    pub const FIRST: Self = Self {
        browse: false,
        ..Self::ALL
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScreenId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub id: ScreenId,
    pub name: String,
    /// In pixels, as the picture is sent, after rotation.
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// A screen that a viewer would like to have to itself on the host, in its
/// own shape. The host makes the nearest it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenShape {
    /// In pixels.
    pub width: u32,
    pub height: u32,
    /// How large things are on it, in percent. 200 makes text twice as large
    /// as on a screen without scaling.
    pub scale: u16,
    pub fps: u16,
}
