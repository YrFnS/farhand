//! Data control comes under two names that say the same: `ext`, which all
//! desktops agree on today, and the older `wlr`.

use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex, PoisonError};

use farhand_platform::Result;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client as ext;
use wayland_protocols_wlr::data_control::v1::client as wlr;

use ext::ext_data_control_device_v1::ExtDataControlDeviceV1;
use ext::ext_data_control_manager_v1::ExtDataControlManagerV1;
use ext::ext_data_control_offer_v1::ExtDataControlOfferV1;
use ext::ext_data_control_source_v1::ExtDataControlSourceV1;
use wlr::zwlr_data_control_device_v1::ZwlrDataControlDeviceV1;
use wlr::zwlr_data_control_manager_v1::ZwlrDataControlManagerV1;
use wlr::zwlr_data_control_offer_v1::ZwlrDataControlOfferV1;
use wlr::zwlr_data_control_source_v1::ZwlrDataControlSourceV1;

use super::serve::{MARK, Offered};
use crate::wire::{Link, ignore_events, lacking};

/// What the desktop said since it was last looked at.
#[derive(Default)]
pub struct Desk {
    /// One for each copy, or `None` when the clipboard was emptied.
    pub offers: Vec<Option<Offer>>,
    pub finished: bool,
}

ignore_events!(Desk: WlSeat, ExtDataControlManagerV1, ZwlrDataControlManagerV1);

type Kinds = Arc<Mutex<Vec<String>>>;

enum OfferProxy {
    Ext(ExtDataControlOfferV1),
    Wlr(ZwlrDataControlOfferV1),
}

/// Something another program copied.
pub struct Offer {
    proxy: OfferProxy,
    kinds: Vec<String>,
}

impl Offer {
    pub fn has(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    pub fn is_ours(&self) -> bool {
        self.has(MARK)
    }

    pub fn receive(&self, kind: &str, to: BorrowedFd<'_>) {
        match &self.proxy {
            OfferProxy::Ext(offer) => offer.receive(kind.into(), to),
            OfferProxy::Wlr(offer) => offer.receive(kind.into(), to),
        }
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        match &self.proxy {
            OfferProxy::Ext(offer) => offer.destroy(),
            OfferProxy::Wlr(offer) => offer.destroy(),
        }
    }
}

pub enum Device {
    Ext(ExtDataControlManagerV1, ExtDataControlDeviceV1),
    Wlr(ZwlrDataControlManagerV1, ZwlrDataControlDeviceV1),
}

impl Device {
    pub fn open(link: &mut Link<Desk>) -> Result<Self> {
        let lacks = || lacking("share the clipboard");
        let seat: WlSeat = link.bind(1).ok_or_else(lacks)?;
        let handle = link.handle();
        let device = if let Some(manager) = link.bind::<ExtDataControlManagerV1>(1) {
            let device = manager.get_data_device(&seat, &handle, ());
            Self::Ext(manager, device)
        } else {
            let manager: ZwlrDataControlManagerV1 = link.bind(2).ok_or_else(lacks)?;
            let device = manager.get_data_device(&seat, &handle, ());
            Self::Wlr(manager, device)
        };
        link.sync()?;
        Ok(device)
    }

    pub fn set(&self, link: &Link<Desk>, content: Arc<Offered>) {
        let handle = link.handle();
        let empty = content.is_empty();
        let kinds = content.kinds();
        macro_rules! set {
            ($manager:expr, $device:expr) => {
                if empty {
                    $device.set_selection(None);
                } else {
                    let source = $manager.create_data_source(&handle, content);
                    for kind in kinds {
                        source.offer(kind.into());
                    }
                    // It lives until something else is copied.
                    $device.set_selection(Some(&source));
                }
            };
        }
        match self {
            Self::Ext(manager, device) => set!(manager, device),
            Self::Wlr(manager, device) => set!(manager, device),
        }
    }
}

macro_rules! listen {
    ($way:ident, $offer:ty, $source:ty, $device:ty, $offer_mod:path, $source_mod:path, $device_mod:path) => {
        const _: () = {
            use $device_mod as device;
            use $offer_mod as offer;
            use $source_mod as source;

            impl Dispatch<$device, ()> for Desk {
                fn event(
                    desk: &mut Self,
                    _: &$device,
                    event: device::Event,
                    (): &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                    match event {
                        device::Event::Selection { id } => {
                            desk.offers.push(id.map(|proxy| Offer {
                                kinds: proxy.data().map(taken).unwrap_or_default(),
                                proxy: OfferProxy::$way(proxy),
                            }));
                        }
                        // What was only marked with the mouse.
                        device::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
                        device::Event::Finished => desk.finished = true,
                        _ => {}
                    }
                }

                event_created_child!(Desk, $device, [
                    device::EVT_DATA_OFFER_OPCODE => ($offer, Kinds::default()),
                ]);
            }

            impl Dispatch<$offer, Kinds> for Desk {
                fn event(
                    _: &mut Self,
                    _: &$offer,
                    event: offer::Event,
                    kinds: &Kinds,
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                    if let offer::Event::Offer { mime_type } = event {
                        let mut kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);
                        kinds.push(mime_type);
                    }
                }
            }

            impl Dispatch<$source, Arc<Offered>> for Desk {
                fn event(
                    _: &mut Self,
                    source: &$source,
                    event: source::Event,
                    content: &Arc<Offered>,
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                    match event {
                        source::Event::Send { mime_type, fd } => content.send(mime_type, fd),
                        source::Event::Cancelled => source.destroy(),
                        _ => {}
                    }
                }
            }
        };
    };
}

fn taken(kinds: &Kinds) -> Vec<String> {
    std::mem::take(&mut kinds.lock().unwrap_or_else(PoisonError::into_inner))
}

listen!(
    Ext,
    ExtDataControlOfferV1,
    ExtDataControlSourceV1,
    ExtDataControlDeviceV1,
    ext::ext_data_control_offer_v1,
    ext::ext_data_control_source_v1,
    ext::ext_data_control_device_v1
);
listen!(
    Wlr,
    ZwlrDataControlOfferV1,
    ZwlrDataControlSourceV1,
    ZwlrDataControlDeviceV1,
    wlr::zwlr_data_control_offer_v1,
    wlr::zwlr_data_control_source_v1,
    wlr::zwlr_data_control_device_v1
);
