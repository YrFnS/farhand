//! A few made-up folders on every pretend device.

use farhand_core::{Direction, Folder, Result};
use farhand_proto::{DeviceId, FolderEntry};

use super::demo::Demo;

pub struct DemoFiles {
    demo: Demo,
    device: DeviceId,
}

const FILES: [(&str, u64); 4] = [
    ("/home/Notes.txt", 1_200),
    ("/home/Pictures/IMG_2041.jpg", 4_100_000),
    ("/home/Pictures/IMG_2042.jpg", 3_800_000),
    ("/home/Videos/Holiday.mp4", 912_000_000),
];

impl DemoFiles {
    pub fn new(demo: &Demo, device: DeviceId) -> Self {
        Self {
            demo: demo.clone(),
            device,
        }
    }

    pub fn list(&self, path: &str) -> Result<Folder> {
        let entry = |path: &str, size: Option<u64>| FolderEntry {
            name: path.rsplit('/').next().unwrap_or(path).into(),
            path: path.into(),
            folder: size.is_none(),
            size: size.unwrap_or(0),
        };
        let mut entries = Vec::new();
        for (file, size) in FILES {
            let Some(rest) = file.strip_prefix(path).and_then(|it| it.strip_prefix('/')) else {
                continue;
            };
            let found = match rest.split_once('/') {
                Some((folder, _)) => entry(&format!("{path}/{folder}"), None),
                None => entry(file, Some(size)),
            };
            if !entries.contains(&found) {
                entries.push(found);
            }
        }
        entries.sort_by_key(|entry| !entry.folder);
        Ok(Folder {
            path: path.into(),
            parent: path.rsplit_once('/').map(|(parent, _)| parent.into()),
            entries,
            cut: false,
        })
    }

    pub fn fetch(&self, paths: Vec<String>) -> Result<u32> {
        let wanted = |file: &str| {
            let mut paths = paths.iter();
            paths.any(|path| file.starts_with(path.as_str()))
        };
        let files = FILES.into_iter().filter(|(file, _)| wanted(file));
        let mut count = 0;
        for (file, size) in files {
            let name = file.rsplit('/').next().unwrap_or(file);
            let demo = self.demo.clone();
            demo.transfer(self.device, name, size, Direction::Receiving, 5);
            count += 1;
        }
        Ok(count)
    }
}
