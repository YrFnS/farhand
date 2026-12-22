use std::fs::File;
use std::os::fd::AsRawFd;
use std::sync::Arc;

use farhand_platform::{DmaBuf, DmaBufPlane};

use crate::drm::{content, describe};

const XR24: u32 = u32::from_le_bytes(*b"XR24");

/// A plain file stands in for a buffer: it has a size and an inode, too.
fn file(name: &str, size: u64) -> File {
    let make = || {
        let path = std::env::temp_dir().join(format!("farhand-{}-{name}", std::process::id()));
        let mut options = File::options();
        let file = options
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        std::fs::remove_file(path)?;
        file.set_len(size)?;
        std::io::Result::Ok(file)
    };
    make().expect("a file in the temporary folder")
}

fn buffer(files: Vec<File>) -> DmaBuf {
    let planes = files.iter().enumerate().map(|(i, file)| DmaBufPlane {
        fd: file.as_raw_fd(),
        offset: i as u32 * 4096,
        stride: 256 + i as u32,
    });
    DmaBuf {
        fourcc: XR24,
        modifier: 0x0100_0000_0000_0002,
        planes: planes.collect(),
        owner: Arc::new(files),
    }
}

#[test]
fn planes_in_the_same_memory_are_one_object() {
    let first = file("one", 65536);
    let second = first.try_clone().unwrap();
    let buffer = buffer(vec![first, second]);
    let out = describe(&buffer).unwrap();
    assert_eq!((out.nb_objects, out.nb_layers), (1, 1));
    assert_eq!(out.objects[0].size, 65536);
    assert_eq!(out.objects[0].fd, buffer.planes[0].fd);
    assert_eq!(out.objects[0].format_modifier, buffer.modifier);
    let layer = &out.layers[0];
    assert_eq!((layer.format, layer.nb_planes), (XR24, 2));
    assert_eq!(
        (layer.planes[1].object_index, layer.planes[1].offset),
        (0, 4096)
    );
    assert_eq!(layer.planes[1].pitch, 257);
}

#[test]
fn planes_in_other_memory_are_objects_of_their_own() {
    let out = describe(&buffer(vec![file("a", 4096), file("b", 8192)])).unwrap();
    assert_eq!(out.nb_objects, 2);
    assert_eq!(out.objects[1].size, 8192);
    assert_eq!(out.layers[0].planes[1].object_index, 1);
}

#[test]
fn what_vaapi_cant_map_is_refused() {
    assert!(content(XR24).is_ok());
    assert!(content(u32::from_le_bytes(*b"RG16")).is_err());
    assert!(describe(&buffer(Vec::new())).is_err());
}
