//! The settings and the paired devices, in memory and on the disk.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use farhand_proto::{DeviceId, DeviceInfo, Reach, Rights};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::kind::Kind;
use crate::util::{clean_name, lock, unix_seconds};
use crate::{Error, PairedDevice, Rates, Result, Settings, disk};

/// Addresses kept for each device, the newest first.
const MAX_ADDRESSES: usize = 8;

pub(crate) struct Store {
    settings_path: PathBuf,
    devices_path: PathBuf,
    kind: Kind,
    inner: Mutex<Inner>,
}

struct Inner {
    settings: Settings,
    devices: Vec<PairedDevice>,
    /// Trust was taken away and the disk doesn't know yet.
    unsaved: bool,
}

impl Store {
    /// Also returns what went wrong, in words for people: a damaged file is
    /// set aside, and what replaces it is never a surprise.
    pub(crate) fn open(
        data_dir: &Path,
        first: Settings,
        kind: Kind,
    ) -> Result<(Self, Vec<String>)> {
        let settings_path = data_dir.join("settings.json");
        let devices_path = data_dir.join(kind.list());
        let mut notices = Vec::new();

        let settings = match read(&settings_path)? {
            File::Good(settings) if Settings::check(&settings).is_ok() => settings,
            File::Missing => {
                first.check()?;
                write(&settings_path, &first)?;
                first
            }
            File::Good(_) | File::Damaged => {
                first.check()?;
                let aside = disk::set_aside(&settings_path)?;
                notices.push(format!(
                    "The settings file made no sense. farhand starts with its first settings, \
                     and the old file is kept as {}.",
                    aside.display()
                ));
                write(&settings_path, &first)?;
                first
            }
        };
        let mut devices: Vec<PairedDevice> = match read(&devices_path)? {
            File::Good(devices) => devices,
            File::Missing => Vec::new(),
            File::Damaged => {
                let aside = disk::set_aside(&devices_path)?;
                notices.push(format!(
                    "{} The old file is kept as {}.",
                    kind.list_was_damaged(),
                    aside.display()
                ));
                Vec::new()
            }
        };
        for device in &mut devices {
            device.rights = both(device.rights, kind.most());
        }
        let store = Self {
            settings_path,
            devices_path,
            kind,
            inner: Mutex::new(Inner {
                settings,
                devices,
                unsaved: false,
            }),
        };
        Ok((store, notices))
    }

    /// Where the app keeps its own things.
    pub(crate) fn folder(&self) -> &Path {
        self.settings_path.parent().unwrap_or(Path::new(""))
    }

    pub(crate) fn settings(&self) -> Settings {
        lock(&self.inner).settings.clone()
    }

    /// Returns the ones before.
    pub(crate) fn set_settings(&self, settings: Settings) -> Result<Settings> {
        settings.check()?;
        let mut inner = lock(&self.inner);
        write(&self.settings_path, &settings)?;
        Ok(std::mem::replace(&mut inner.settings, settings))
    }

    pub(crate) fn devices(&self) -> Vec<PairedDevice> {
        lock(&self.inner).devices.clone()
    }

    pub(crate) fn device(&self, id: DeviceId) -> Option<PairedDevice> {
        lock(&self.inner)
            .devices
            .iter()
            .find(|device| device.id == id)
            .cloned()
    }

    /// What the device may do here at this moment. Nothing, once it isn't
    /// paired.
    pub(crate) fn rights(&self, id: DeviceId) -> Rights {
        self.device(id).map_or(Rights::NONE, |device| device.rights)
    }

    /// Adds a device that just proved itself, or that an administrator allows
    /// at a door. One that was paired already keeps the name and the rights
    /// its owner gave it here.
    pub(crate) fn pair(&self, id: DeviceId, info: &DeviceInfo) -> Result<PairedDevice> {
        self.change(|settings, devices| {
            if let Some(known) = devices.iter_mut().find(|device| device.id == id) {
                known.platform = info.platform;
                match self.kind {
                    Kind::Device => {}
                    // Who allows it once more, means what that gives.
                    Kind::Door => {
                        known.name = clean_name(&info.name);
                        known.rights = self.kind.first_rights(settings);
                    }
                }
                known.last_seen = Some(unix_seconds());
                return Ok(known.clone());
            }
            let device = PairedDevice {
                id,
                name: clean_name(&info.name),
                platform: info.platform,
                rights: self.kind.first_rights(settings),
                addresses: Vec::new(),
                last_seen: Some(unix_seconds()),
                relays: Vec::new(),
                wake: Vec::new(),
                rates: Rates::default(),
            };
            devices.push(device.clone());
            Ok(device)
        })
    }

    /// What is taken counts even when this fails. What is given doesn't.
    pub(crate) fn set_rights(&self, id: DeviceId, rights: Rights) -> Result<()> {
        let saved = self.change_device(id, |device| device.rights = rights);
        if saved.is_err() {
            self.take_away(|devices| {
                for device in devices.iter_mut().filter(|device| device.id == id) {
                    device.rights = both(device.rights, rights);
                }
            });
        }
        saved
    }

    pub(crate) fn rename(&self, id: DeviceId, name: &str) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::BadSetting(String::from("a device needs a name")));
        }
        self.change_device(id, |device| device.name = clean_name(name))
    }

    /// The device is out even when this fails: a full disk, which it may have
    /// filled itself, is no reason to keep it. Another try then saves it.
    pub(crate) fn unpair(&self, id: DeviceId) -> Result<()> {
        let unsaved = lock(&self.inner).unsaved;
        let saved = self.change(|_, devices| {
            let before = devices.len();
            devices.retain(|device| device.id != id);
            if devices.len() == before && !unsaved {
                Err(Error::NotPaired)
            } else {
                Ok(())
            }
        });
        if matches!(saved, Err(Error::Storage { .. })) {
            self.take_away(|devices| devices.retain(|device| device.id != id));
        }
        saved
    }

    /// In memory only. The next change that can be saved saves this too.
    fn take_away(&self, change: impl FnOnce(&mut Vec<PairedDevice>)) {
        let mut inner = lock(&self.inner);
        change(&mut inner.devices);
        inner.unsaved = true;
    }

    /// The device was reached at these addresses just now.
    pub(crate) fn seen(&self, id: DeviceId, addresses: &[SocketAddr]) -> Result<()> {
        self.change_device(id, |device| {
            device.last_seen = Some(unix_seconds());
            for address in addresses.iter().rev() {
                let address = address.to_string();
                device.addresses.retain(|known| *known != address);
                device.addresses.insert(0, address);
            }
            device.addresses.truncate(MAX_ADDRESSES);
        })
    }

    /// What the device said about itself. Returns whether that was new.
    pub(crate) fn reach(&self, id: DeviceId, reach: Reach) -> Result<bool> {
        let mut new = false;
        self.change_device(id, |device| {
            new = device.relays != reach.relays || device.wake != reach.wake;
            device.relays = reach.relays;
            device.wake = reach.wake;
        })?;
        Ok(new)
    }

    /// How much video the way to the device carried.
    pub(crate) fn carried(&self, id: DeviceId, near: bool, kbps: u32) -> Result<()> {
        self.change_device(id, |device| {
            let rates = &mut device.rates;
            *(if near {
                &mut rates.near
            } else {
                &mut rates.far
            }) = kbps;
        })
    }

    fn change_device(&self, id: DeviceId, change: impl FnOnce(&mut PairedDevice)) -> Result<()> {
        self.change(|_, devices| {
            let device = devices
                .iter_mut()
                .find(|device| device.id == id)
                .ok_or(Error::NotPaired)?;
            change(device);
            Ok(())
        })
    }

    /// Saves first, so that nobody is trusted who isn't on the disk too.
    fn change<T>(
        &self,
        change: impl FnOnce(&Settings, &mut Vec<PairedDevice>) -> Result<T>,
    ) -> Result<T> {
        let mut inner = lock(&self.inner);
        let mut devices = inner.devices.clone();
        let result = change(&inner.settings, &mut devices)?;
        if devices != inner.devices || inner.unsaved {
            write(&self.devices_path, &devices)?;
            inner.devices = devices;
            inner.unsaved = false;
        }
        Ok(result)
    }
}

/// There may be room again by now.
impl Drop for Store {
    fn drop(&mut self) {
        let inner = lock(&self.inner);
        if inner.unsaved {
            // Whoever took the trust away was told that it isn't saved.
            let _ = write(&self.devices_path, &inner.devices);
        }
    }
}

fn both(a: Rights, b: Rights) -> Rights {
    Rights {
        view: a.view && b.view,
        control: a.control && b.control,
        clipboard: a.clipboard && b.clipboard,
        files: a.files && b.files,
        unattended: a.unattended && b.unattended,
        browse: a.browse && b.browse,
    }
}

enum File<T> {
    Missing,
    Good(T),
    Damaged,
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<File<T>> {
    Ok(match disk::read(path)? {
        None => File::Missing,
        Some(bytes) => serde_json::from_slice(&bytes).map_or(File::Damaged, File::Good),
    })
}

fn write<T: Serialize>(path: &Path, content: &T) -> Result<()> {
    let mut text = serde_json::to_vec_pretty(content)
        .map_err(|error| disk::storage(path)(std::io::Error::other(error)))?;
    text.push(b'\n');
    disk::replace(path, &text)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
