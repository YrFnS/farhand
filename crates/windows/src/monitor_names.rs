//! The names people know their monitors by.

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
    QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// Like `\\.\DISPLAY1`.
    pub device: String,
    /// Empty when the monitor doesn't say.
    pub name: String,
    /// Tells this monitor at this socket from every other.
    pub path: String,
}

/// What Windows' display settings know a monitor by.
#[derive(Debug, Clone, Copy)]
pub struct Monitor {
    pub adapter: LUID,
    pub id: u32,
}

/// A name in a fixed field, up to the first zero.
pub fn text(field: &[u16]) -> String {
    let end = field.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&field[..end.unwrap_or(field.len())])
}

/// Every monitor in use. Empty when Windows won't say, as over Remote
/// Desktop; the screens work without their names.
pub fn read() -> Vec<Named> {
    paths().iter().filter_map(named).collect()
}

/// The monitor that shows the screen `device`, which is like
/// `\\.\DISPLAY1`.
pub fn monitor(device: &str) -> Option<Monitor> {
    let path = paths()
        .into_iter()
        .find(|path| screen(path).as_deref() == Some(device))?;
    Some(Monitor {
        adapter: path.targetInfo.adapterId,
        id: path.targetInfo.id,
    })
}

fn paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    // A monitor may be plugged in between the two calls, so try again then.
    for _ in 0..3 {
        let (mut paths, mut modes) = (0, 0);
        // SAFETY: both pointers are to live numbers, which the call fills.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &raw mut paths, &raw mut modes)
        };
        if sized != ERROR_SUCCESS {
            break;
        }
        let mut path_list = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode_list = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        // SAFETY: each list is as long as the number given with it, and the
        // call lowers the numbers to what it filled.
        let read = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &raw mut paths,
                path_list.as_mut_ptr(),
                &raw mut modes,
                mode_list.as_mut_ptr(),
                None,
            )
        };
        if read == ERROR_SUCCESS {
            path_list.truncate(paths as usize);
            return path_list;
        }
        if read != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    Vec::new()
}

/// The name of the screen that goes this way.
fn screen(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            path.sourceInfo.adapterId,
            path.sourceInfo.id,
        ),
        ..DISPLAYCONFIG_SOURCE_DEVICE_NAME::default()
    };
    // SAFETY: the pointer is to a whole request, which starts with a header
    // that says its kind and its size, and the call fills the rest of it.
    let answer = unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) };
    (answer == 0).then(|| text(&source.viewGdiDeviceName))
}

fn named(path: &DISPLAYCONFIG_PATH_INFO) -> Option<Named> {
    let device = screen(path)?;
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            path.targetInfo.adapterId,
            path.targetInfo.id,
        ),
        ..DISPLAYCONFIG_TARGET_DEVICE_NAME::default()
    };
    // SAFETY: as above. If it fails, the names stay empty.
    _ = unsafe { DisplayConfigGetDeviceInfo((&raw mut target).cast()) };
    let mut name = text(&target.monitorFriendlyDeviceName);
    let built_in = [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    ];
    // The panel of a laptop has no name of its own.
    if name.is_empty() && built_in.contains(&target.outputTechnology) {
        name = "Built-in screen".into();
    }
    Some(Named {
        device,
        name,
        path: text(&target.monitorDevicePath),
    })
}

/// The start of a question about a `T`.
pub fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}
