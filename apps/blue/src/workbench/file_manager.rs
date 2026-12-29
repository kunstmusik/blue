mod preferences;
mod tree;
mod view;

use crate::zoom::preferences::config_dir;
use blue_host::file_manager::{self, Kind, Listing, Root};
use gpui_kit::*;
use preferences::{Edit, Preferences};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tree::{Folder, Key, Level, Listings, Projection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileTarget {
    Audio,
    SoundFont,
}

impl FileTarget {
    fn for_path(path: &Path) -> Option<Self> {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sf2"))
        {
            Some(Self::SoundFont)
        } else if super::audio_player::is_audio_path(path) {
            Some(Self::Audio)
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub(super) struct FileDrag(pub blue_host::file_manager::Entry);

pub(super) struct FileDragPreview(SharedString);

impl Render for FileDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::style::drag_root(cx)
            .px(crate::style::unit(8.))
            .py(crate::style::unit(4.))
            .rounded(crate::style::unit(4.))
            .child(crate::style::observed("drag-preview", self.0.clone()))
    }
}

type Open = dyn Fn(FileTarget, PathBuf, &mut Window, &mut App);

enum Job {
    Roots(Option<Edit>),
    Folder(Folder),
}

enum Outcome {
    Roots(Preferences, Vec<Root>),
    Folder(Key, Result<Listing, SharedString>),
}

struct Running {
    cancelled: Arc<AtomicBool>,
    listing: bool,
}

struct OpenRequest {
    folder: Folder,
    target: FileTarget,
    host: AnyWindowHandle,
}

pub(super) struct FileManager {
    focus: FocusHandle,
    open: Rc<Open>,
    profile: Option<PathBuf>,
    home: Option<PathBuf>,
    started: bool,
    roots: Vec<Root>,
    preferences: Preferences,
    tree: Projection,
    listings: Listings,
    levels: Vec<Level>,
    pending_roots: bool,
    pending_edit: Option<Edit>,
    preference_busy: bool,
    running: Option<Running>,
    error: Option<SharedString>,
    single_click: Option<Task<()>>,
    host: Option<AnyWindowHandle>,
    open_pending: bool,
    open_current: bool,
    queued_open: Option<OpenRequest>,
}

impl FileManager {
    pub(super) fn new(
        open: impl Fn(FileTarget, PathBuf, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(all(feature = "visual-audit", target_os = "macos"))]
        if let Some(audit) = cx.try_global::<super::visual_audit::Audit>() {
            return Self::with_paths(None, Some(audit.home.clone()), open, cx);
        }
        Self::with_paths(
            config_dir().map(|dir| dir.join("file-manager.json")),
            std::env::home_dir(),
            open,
            cx,
        )
    }

    fn with_paths(
        profile: Option<PathBuf>,
        home: Option<PathBuf>,
        open: impl Fn(FileTarget, PathBuf, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus: cx.focus_handle(),
            open: Rc::new(open),
            profile,
            home,
            started: false,
            roots: Vec::new(),
            preferences: Preferences::default(),
            tree: Projection::default(),
            listings: Listings::new(),
            levels: vec![Level::new(None)],
            pending_roots: true,
            pending_edit: None,
            preference_busy: false,
            running: None,
            error: None,
            single_click: None,
            host: None,
            open_pending: false,
            open_current: false,
            queued_open: None,
        }
    }

    /// Browse a test folder and never touch the user's saved favorites.
    #[cfg(test)]
    pub(super) fn use_home(&mut self, home: PathBuf) {
        assert!(!self.started);
        self.profile = None;
        self.home = Some(home);
    }

    pub(super) fn reset_activations(&mut self) {
        self.host = None;
        self.single_click.take();
        self.cancel_open();
    }

    pub(super) fn rehost(&mut self, window: &Window) {
        let host = window.window_handle();
        if self.host != Some(host) {
            self.reset_activations();
            self.host = Some(host);
        }
    }

    fn cancel_open(&mut self) {
        self.open_current = false;
        self.queued_open = None;
    }

    fn level(&self) -> &Level {
        self.levels.last().expect("roots level")
    }

    fn level_mut(&mut self) -> &mut Level {
        self.levels.last_mut().expect("roots level")
    }

    fn selected(&self) -> Option<usize> {
        let selected = self.level().selected.as_ref()?;
        self.tree
            .rows
            .iter()
            .position(|row| &row.folder.key == selected)
    }

    fn select(&mut self, key: Key) {
        if self.level().selected.as_ref() != Some(&key) {
            self.cancel_open();
            self.level_mut().selected = Some(key);
        }
    }

    fn update_rows(&mut self, cx: &mut Context<Self>) {
        self.tree = tree::project(&self.roots, &self.listings, &self.levels);
        if self.selected().is_none() {
            self.level_mut().selected = None;
            self.cancel_open();
        }
        cx.notify();
    }

    fn cancel_listing(&self) {
        if let Some(running) = &self.running
            && running.listing
        {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn refresh_roots(&mut self, cx: &mut Context<Self>) {
        self.cancel_listing();
        self.single_click.take();
        self.cancel_open();
        self.pending_roots = true;
        self.error = None;
        self.schedule(cx);
        cx.notify();
    }

    fn edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        if self.preference_busy {
            return;
        }
        self.preference_busy = true;
        self.pending_edit = Some(edit);
        self.refresh_roots(cx);
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let job = if std::mem::take(&mut self.pending_roots) {
            Job::Roots(self.pending_edit.take())
        } else {
            let Some(row) = self.tree.rows.iter().find(|row| {
                !row.cycle
                    && self.level().expanded.contains(&row.folder.key)
                    && !self.listings.contains_key(&row.folder.key)
            }) else {
                return;
            };
            Job::Folder(row.folder.clone())
        };
        let is_edit = matches!(&job, Job::Roots(Some(_)));
        let cancelled = Arc::new(AtomicBool::new(false));
        self.running = Some(Running {
            cancelled: cancelled.clone(),
            listing: matches!(&job, Job::Folder(_)),
        });
        let profile = self.profile.clone();
        let home = self.home.clone();
        let token = cancelled.clone();
        let task = cx.background_spawn(async move {
            match job {
                Job::Roots(edit) => {
                    preferences::load_roots(profile.as_deref(), home.as_deref(), edit, &token)
                        .map(|(preferences, roots)| Outcome::Roots(preferences, roots))
                }
                Job::Folder(folder) => Ok(Outcome::Folder(
                    folder.key,
                    file_manager::list(&folder.entry, &token)
                        .map_err(|error| error.to_string().into()),
                )),
            }
        });
        cx.spawn(async move |weak, cx| {
            let outcome = task.await;
            _ = weak.update(cx, |panel, cx| {
                panel.running = None;
                if is_edit {
                    panel.preference_busy = false;
                }
                if !cancelled.load(Ordering::Relaxed) {
                    panel.apply(outcome, cx);
                }
                panel.schedule(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn apply(&mut self, outcome: std::io::Result<Outcome>, cx: &mut Context<Self>) {
        match outcome {
            Ok(Outcome::Roots(preferences, roots)) => {
                if self.roots != roots {
                    self.cancel_open();
                }
                let root_is_current = |path: &Path| {
                    roots.iter().any(|root| {
                        root.entry.path == path
                            && self
                                .roots
                                .iter()
                                .find(|old| old.entry.path == path)
                                .is_some_and(|old| {
                                    file_manager::same_identity(
                                        &old.entry.canonical,
                                        &root.entry.canonical,
                                    )
                                })
                    })
                };
                self.preferences = preferences;
                self.levels.truncate(
                    self.levels
                        .iter()
                        .position(|level| {
                            level
                                .folder
                                .as_ref()
                                .is_some_and(|folder| !root_is_current(&folder.key.root))
                        })
                        .unwrap_or(self.levels.len()),
                );
                for level in &mut self.levels {
                    level.expanded.retain(|key| root_is_current(&key.root));
                }
                self.listings.retain(|key, _| root_is_current(&key.root));
                self.roots = roots;
            }
            Ok(Outcome::Folder(key, listing)) => {
                self.listings.insert(key, listing);
            }
            Err(error) => self.error = Some(error.to_string().into()),
        }
        self.update_rows(cx);
    }

    fn current_row(&self, key: &Key) -> Option<&tree::Row> {
        self.tree.rows.iter().find(|row| &row.folder.key == key)
    }

    fn toggle(&mut self, key: &Key, cx: &mut Context<Self>) {
        let Some(row) = self.current_row(key) else {
            return;
        };
        if row.folder.entry.kind != Kind::Directory || row.cycle {
            return;
        }
        if self.level().expanded.contains(key) {
            self.cancel_listing();
            self.level_mut()
                .expanded
                .retain(|candidate| !key.contains(candidate));
            self.prune_listings();
        } else {
            self.expand(key, cx);
        }
        self.update_rows(cx);
        self.schedule(cx);
    }

    fn expand(&mut self, key: &Key, cx: &mut Context<Self>) {
        if self.level().expanded.contains(key) {
            return;
        }
        let retained = self
            .levels
            .iter()
            .map(|level| level.expanded.len())
            .sum::<usize>();
        if retained >= tree::MAX_FOLDERS {
            self.error = Some("Collapse a folder before opening another.".into());
            cx.notify();
        } else {
            self.level_mut().expanded.insert(key.clone());
        }
    }

    fn prune_listings(&mut self) {
        self.listings
            .retain(|key, _| self.levels.iter().any(|level| level.expanded.contains(key)));
    }

    fn refresh_folder(&mut self, key: &Key, cx: &mut Context<Self>) {
        if self
            .current_row(key)
            .is_none_or(|row| row.cycle || row.folder.entry.kind != Kind::Directory)
        {
            return;
        }
        self.single_click.take();
        self.cancel_open();
        self.cancel_listing();
        self.error = None;
        for level in &mut self.levels {
            level
                .expanded
                .retain(|candidate| key == candidate || !key.contains(candidate));
        }
        self.listings
            .retain(|candidate, _| !key.contains(candidate));
        self.expand(key, cx);
        self.update_rows(cx);
        self.schedule(cx);
    }

    fn focus_folder(&mut self, folder: Folder, cx: &mut Context<Self>) {
        if self
            .level()
            .folder
            .as_ref()
            .is_some_and(|current| current.key == folder.key)
        {
            return;
        }
        let mut chain = vec![folder.clone()];
        let mut parent = folder.key.parent();
        while let Some(key) = parent {
            if self
                .level()
                .folder
                .as_ref()
                .is_some_and(|folder| folder.key == key)
            {
                break;
            }
            let Some(row) = self.current_row(&key) else {
                break;
            };
            chain.push(row.folder.clone());
            parent = key.parent();
        }
        if self.levels.len() + chain.len() > tree::MAX_FOCUS_DEPTH {
            self.error = Some("Return to Roots before focusing another folder.".into());
            cx.notify();
            return;
        }
        self.cancel_listing();
        self.cancel_open();
        self.levels.extend(
            chain
                .into_iter()
                .rev()
                .map(|folder| Level::new(Some(folder))),
        );
        self.update_rows(cx);
        self.schedule(cx);
    }

    fn return_to(&mut self, index: usize, cx: &mut Context<Self>) {
        if index + 1 >= self.levels.len() {
            return;
        }
        self.single_click.take();
        self.cancel_open();
        self.cancel_listing();
        self.levels.truncate(index + 1);
        self.prune_listings();
        self.update_rows(cx);
        self.schedule(cx);
    }

    fn click(&mut self, key: Key, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.single_click.take();
        self.select(key.clone());
        window.focus(&self.focus, cx);
        if event.click_count() > 1 {
            self.activate(&key, window, cx);
        } else if self
            .current_row(&key)
            .is_some_and(|row| row.folder.entry.kind == Kind::Directory && !row.cycle)
        {
            let timeout = cx.background_executor().timer(Duration::from_millis(250));
            self.single_click = Some(cx.spawn_in(window, async move |weak, cx| {
                timeout.await;
                _ = weak.update_in(cx, |panel, window, cx| {
                    panel.single_click.take();
                    if panel.focus.is_focused(window)
                        && panel.level().selected.as_ref() == Some(&key)
                    {
                        panel.toggle(&key, cx);
                    }
                });
            }));
        }
        cx.notify();
    }

    fn activate(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.current_row(key) else {
            return;
        };
        if row.cycle {
            return;
        }
        let folder = row.folder.clone();
        match folder.entry.kind {
            Kind::Directory => self.focus_folder(folder, cx),
            Kind::File => self.open_file(folder, window, cx),
        }
    }

    fn open_file(&mut self, folder: Folder, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = FileTarget::for_path(&folder.entry.path) else {
            return;
        };
        self.rehost(window);
        self.open_current = false;
        self.queued_open = Some(OpenRequest {
            folder,
            target,
            host: window.window_handle(),
        });
        self.error = None;
        self.schedule_open(cx);
    }

    fn schedule_open(&mut self, cx: &mut Context<Self>) {
        if self.open_pending {
            return;
        }
        let Some(OpenRequest {
            folder,
            target,
            host,
        }) = self.queued_open.take()
        else {
            return;
        };
        let entry = folder.entry.clone();
        let validated = cx.background_spawn(async move { entry.revalidate() });
        self.open_pending = true;
        self.open_current = true;
        cx.spawn(async move |weak, cx| {
            let result = validated.await;
            let current = weak
                .update(cx, |panel, cx| {
                    panel.open_pending = false;
                    let current = std::mem::take(&mut panel.open_current)
                        && panel.host == Some(host)
                        && panel.level().selected.as_ref() == Some(&folder.key)
                        && panel
                            .current_row(&folder.key)
                            .is_some_and(|row| row.folder.entry == folder.entry);
                    panel.schedule_open(cx);
                    current
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            _ = host.update(cx, |_, window, cx| {
                _ = weak.update(cx, |panel, cx| {
                    if panel.host != Some(host) || !panel.focus.is_focused(window) {
                        return;
                    }
                    match result {
                        Ok(path) => (panel.open)(target, path, window, cx),
                        Err(error) => panel.error = Some(error.to_string().into()),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn navigate(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let index = self.selected();
        let row = index.and_then(|index| self.tree.rows.get(index)).cloned();
        let destination = match key {
            "up" | "down" | "home" | "end" if !self.tree.rows.is_empty() => {
                let last = self.tree.rows.len() - 1;
                Some(match key {
                    "up" => index.map_or(last, |i| i.saturating_sub(1)),
                    "down" => index.map_or(0, |i| (i + 1).min(last)),
                    "home" => 0,
                    _ => last,
                })
            }
            "enter" => {
                if let Some(row) = row {
                    self.activate(&row.folder.key, window, cx);
                }
                None
            }
            "space" | "right" | "left" => {
                let Some(row) = row else { return };
                let expanded = self.level().expanded.contains(&row.folder.key);
                if (key == "left" && expanded) || (key == "right" && !expanded) || key == "space" {
                    self.toggle(&row.folder.key, cx);
                    None
                } else if key == "right" {
                    index.map(|index| index + 1).filter(|index| {
                        self.tree
                            .rows
                            .get(*index)
                            .is_some_and(|child| child.depth > row.depth)
                    })
                } else {
                    row.folder.key.parent().and_then(|parent| {
                        self.tree
                            .rows
                            .iter()
                            .position(|row| row.folder.key == parent)
                    })
                }
            }
            "backspace" if self.levels.len() > 1 => {
                self.return_to(self.levels.len() - 2, cx);
                None
            }
            "escape"
                if self.single_click.is_some()
                    || self.open_current
                    || self.queued_open.is_some() =>
            {
                self.single_click.take();
                self.cancel_open();
                None
            }
            _ => return,
        };
        if let Some(index) = destination {
            self.select(self.tree.rows[index].folder.key.clone());
            self.level()
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }
}

impl Focusable for FileManager {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for FileManager {
    fn drop(&mut self) {
        self.cancel_listing();
    }
}

#[cfg(test)]
mod tests;
