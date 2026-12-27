//! Looking through the files of another device, in the main window. One
//! folder at a time, and each question on a thread, as the other device may
//! take a while.

use std::sync::Arc;
use std::thread;

use farhand_core::Folder;
use farhand_proto::DeviceId;
use slint::{ComponentHandle, Model};

use super::acts::for_device;
use super::ui::sync;
use super::{App, post};
use crate::lang::tr;
use crate::net::Look;
use crate::{Act, Data, Entry, FilesShown, words};

/// The page in the main window.
const PAGE: i32 = 6;

pub(super) struct Browsing {
    device: DeviceId,
    look: Arc<Look>,
    folder: Folder,
    picked: Vec<bool>,
    /// What is being asked for, or was last.
    path: String,
    /// Counts the questions: an answer to an older one is late.
    asked: u64,
}

impl App {
    fn browse(&mut self, device: DeviceId) {
        let look = self
            .net()
            .and_then(|net| net.browse(device).map_err(|error| error.to_string()));
        let Some(look) = self.check(look) else { return };
        self.browsing = Some(Browsing {
            device,
            look: Arc::new(look),
            folder: Folder {
                path: String::new(),
                parent: None,
                entries: Vec::new(),
                cut: false,
            },
            picked: Vec::new(),
            path: String::new(),
            asked: 0,
        });
        if let Some(main) = &self.main {
            main.set_page(PAGE);
        }
        self.list(String::new());
    }

    pub(super) fn browse_over(&mut self) {
        if let Some(browsing) = self.browsing.take() {
            // It may still wait for an answer, and then goes with that.
            drop(browsing);
            sync(&self.rows.entries, Vec::new());
        }
    }

    fn list(&mut self, path: String) {
        let Some(browsing) = &mut self.browsing else {
            return;
        };
        browsing.path.clone_from(&path);
        self.ask(move |look| look.list(&path), App::listed);
    }

    fn listed(&mut self, folder: farhand_core::Result<Folder>) {
        let Some(browsing) = &mut self.browsing else {
            return;
        };
        match folder {
            Ok(folder) => {
                browsing.picked = vec![false; folder.entries.len()];
                browsing.folder = folder;
                self.show_files(false, "");
            }
            Err(error) => self.show_files(false, &words::sentence(&error.to_string())),
        }
    }

    fn get_picked(&mut self) {
        let Some(browsing) = &self.browsing else {
            return;
        };
        let entries = browsing.folder.entries.iter().zip(&browsing.picked);
        let paths: Vec<String> = entries
            .filter(|(_, picked)| **picked)
            .map(|(entry, _)| entry.path.clone())
            .collect();
        self.ask(
            move |look| look.fetch(paths),
            |app, fetched| {
                app.show_files(false, "");
                if app.check(fetched).is_some()
                    && let Some(main) = &app.main
                {
                    main.set_page(1);
                }
            },
        );
    }

    /// Asks away from the windows' thread. What comes back counts only when
    /// nothing else was asked since.
    fn ask<T: Send + 'static>(
        &mut self,
        ask: impl FnOnce(&Look) -> T + Send + 'static,
        done: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let Some(browsing) = &mut self.browsing else {
            return;
        };
        browsing.asked += 1;
        let (look, asked) = (Arc::clone(&browsing.look), browsing.asked);
        let asking = move || {
            let answer = ask(&look);
            post(move |app| {
                let same = |now: &Browsing| Arc::ptr_eq(&now.look, &look) && now.asked == asked;
                if app.browsing.as_ref().is_some_and(same) {
                    done(app, answer);
                }
            });
        };
        let started = thread::Builder::new()
            .name("farhand-browse".into())
            .spawn(asking);
        if let Err(error) = started {
            self.show_files(false, &tr!("Nothing can be asked: {why}", why = error));
        } else {
            self.show_files(true, "");
        }
    }

    fn show_files(&self, busy: bool, trouble: &str) {
        let (Some(main), Some(browsing)) = (&self.main, &self.browsing) else {
            return;
        };
        let folder = &browsing.folder;
        main.global::<Data>().set_files(FilesShown {
            device: self.name_of(browsing.device).into(),
            path: folder.path.as_str().into(),
            can_go_up: folder.parent.is_some(),
            busy,
            trouble: trouble.into(),
            cut: folder.cut,
            picked: browsing.picked.iter().filter(|picked| **picked).count() as i32,
        });
        let entries = folder.entries.iter().zip(&browsing.picked);
        let rows = entries.map(|(entry, picked)| Entry {
            name: entry.name.as_str().into(),
            size: if entry.folder {
                "".into()
            } else {
                words::bytes(entry.size).into()
            },
            folder: entry.folder,
            picked: *picked,
        });
        sync(&self.rows.entries, rows.collect());
    }

    fn pick(&mut self, row: i32, on: bool) {
        if let Some(browsing) = &mut self.browsing
            && let Ok(row) = usize::try_from(row)
            && let Some(picked) = browsing.picked.get_mut(row)
        {
            *picked = on;
            if let Some(mut entry) = self.rows.entries.row_data(row) {
                entry.picked = on;
                self.rows.entries.set_row_data(row, entry);
            }
            self.show_files(false, "");
        }
    }
}

pub(super) fn connect_browse(act: &Act<'_>) {
    act.on_browse(|id| for_device(&id, App::browse));
    act.on_browse_over(|| post(App::browse_over));
    act.on_browse_into(|row| {
        post(move |app| {
            let entry = usize::try_from(row).ok().and_then(|row| {
                let browsing = app.browsing.as_ref()?;
                browsing.folder.entries.get(row)
            });
            if let Some(path) = entry.map(|entry| entry.path.clone()) {
                app.list(path);
            }
        });
    });
    act.on_browse_up(|| {
        post(|app| {
            let above = |browsing: &Browsing| browsing.folder.parent.clone();
            if let Some(path) = app.browsing.as_ref().and_then(above) {
                app.list(path);
            }
        });
    });
    act.on_browse_again(|| {
        post(|app| {
            if let Some(path) = app.browsing.as_ref().map(|browsing| browsing.path.clone()) {
                app.list(path);
            }
        });
    });
    act.on_pick(|row, on| post(move |app| app.pick(row, on)));
    act.on_get_picked(|| post(App::get_picked));
}
