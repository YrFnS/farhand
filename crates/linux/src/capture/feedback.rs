//! Which graphics card the desktop draws on, and which buffers it accepts.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::{
    self as feedback, ZwpLinuxDmabufFeedbackV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use super::Desk;
use crate::wire::{ANSWER, Link};

/// One row of the desktop's table: a format, four unused bytes, a modifier.
const ROW: usize = 16;
/// Rows are named by 16-bit numbers.
const LARGEST_TABLE: usize = ROW << 16;

#[derive(Debug, Default, Clone)]
pub struct Feedback {
    /// The device number of the card.
    pub device: u64,
    /// Formats and modifiers that card takes, best first.
    pairs: Vec<(u32, u64)>,
}

impl Feedback {
    pub fn modifiers(&self, fourcc: u32) -> impl Iterator<Item = u64> {
        self.pairs
            .iter()
            .filter(move |pair| pair.0 == fourcc)
            .map(|pair| pair.1)
    }

    pub fn lists(&self, fourcc: u32, modifier: u64) -> bool {
        self.pairs.contains(&(fourcc, modifier))
    }
}

/// Pairs for one device.
type Group = (Option<u64>, Vec<(u32, u64)>);

/// What came so far.
#[derive(Default)]
struct Hearing {
    table: Vec<u8>,
    main: Option<u64>,
    group: Group,
    groups: Vec<Group>,
    done: bool,
}

impl Hearing {
    fn rows(&self, numbers: &[u8]) -> Vec<(u32, u64)> {
        numbers
            .as_chunks()
            .0
            .iter()
            .filter_map(|number| {
                let at = usize::from(u16::from_ne_bytes(*number)) * ROW;
                let row = self.table.get(at..at + ROW)?;
                let format = u32::from_ne_bytes(row[..4].try_into().ok()?);
                Some((format, u64::from_ne_bytes(row[8..].try_into().ok()?)))
            })
            .collect()
    }

    fn finish(&mut self) -> Option<Feedback> {
        let device = self.main?;
        let pairs = self
            .groups
            .drain(..)
            .filter(|group| group.0 == self.main)
            .flat_map(|group| group.1)
            .collect();
        Some(Feedback { device, pairs })
    }
}

pub fn ask(link: &mut Link<Desk>, dmabuf: &ZwpLinuxDmabufV1) -> Option<Feedback> {
    let hearing = Arc::new(Mutex::new(Hearing::default()));
    let object = dmabuf.get_default_feedback(&link.handle(), hearing.clone());
    let lock = || hearing.lock().unwrap_or_else(PoisonError::into_inner);
    let done = link.wait(Instant::now() + ANSWER, |_| lock().done);
    object.destroy();
    if !done.ok()? {
        return None;
    }
    lock().finish()
}

fn device(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes.try_into().ok()?))
}

fn read_table(file: File, size: u32) -> Option<Vec<u8>> {
    let size = usize::try_from(size).ok().filter(|s| *s <= LARGEST_TABLE)?;
    let mut table = vec![0; size];
    file.read_exact_at(&mut table, 0).ok()?;
    Some(table)
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, Arc<Mutex<Hearing>>> for Desk {
    fn event(
        _: &mut Self,
        _: &ZwpLinuxDmabufFeedbackV1,
        event: feedback::Event,
        hearing: &Arc<Mutex<Hearing>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut hearing = hearing.lock().unwrap_or_else(PoisonError::into_inner);
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "the flags are about showing buffers, not filling them"
        )]
        match event {
            feedback::Event::FormatTable { fd, size } => {
                hearing.table = read_table(File::from(fd), size).unwrap_or_default();
            }
            feedback::Event::MainDevice { device: bytes } => hearing.main = device(&bytes),
            feedback::Event::TrancheTargetDevice { device: bytes } => {
                hearing.group.0 = device(&bytes);
            }
            feedback::Event::TrancheFormats { indices } => {
                let rows = hearing.rows(&indices);
                hearing.group.1.extend(rows);
            }
            feedback::Event::TrancheDone => {
                let group = std::mem::take(&mut hearing.group);
                hearing.groups.push(group);
            }
            feedback::Event::Done => hearing.done = true,
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "feedback_tests.rs"]
mod tests;
