//! The list captures its exact destination. Local effects keep routing
//! provenance and project Cut remains local to its existing guarded history operation.
use super::{Chain, MixerPanel, Workbench, inserts::Scope};
use crate::history::CommandError;
use crate::project::MixerClipboard;
use crate::workbench::{
    PanelId, Playback, effects, file_drop,
    file_manager::FileDrag,
    files,
    library_transfer::{self, DragOrigin, ProjectDrag, Transfer as LibraryTransfer},
};
use blue_data::project::{MixerChannel, MixerChannelKind, MixerEdit, MixerEntryKind, MixerTap};
use blue_host::libraries::LibraryType;
use gpui_kit::*;

#[derive(Clone)]
pub(in crate::workbench) struct NewEffect {
    scope: Scope,
    input: Option<EntityId>,
    pub(in crate::workbench) channel: String,
    pub(in crate::workbench) tap: MixerTap,
}

impl EventEmitter<NewEffect> for MixerPanel {}

impl NewEffect {
    pub(in crate::workbench) fn current(
        &self,
        panel: &MixerPanel,
        host: AnyWindowHandle,
        cx: &App,
    ) -> bool {
        self.scope.live(panel, host, cx)
            && panel
                .state
                .as_ref()
                .is_some_and(|s| s.mixer.channels.iter().any(|ch| ch.id == self.channel))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Duplicate,
    Cut,
    Copy,
    Paste,
}

enum Anchor {
    Before(String),
    After(String),
}

impl Anchor {
    fn id(&self) -> &String {
        match self {
            Self::Before(id) | Self::After(id) => id,
        }
    }
}

struct Transfer {
    scope: Scope,
    action: Action,
    chain: Chain,
    anchor: Option<Anchor>,
    library: Option<LibraryPaste>,
}

enum LibraryPaste {
    Clipboard(LibraryTransfer),
    LibraryDrop(LibraryTransfer),
    ProjectDrop(LibraryTransfer),
}

impl LibraryPaste {
    fn value(&self) -> &LibraryTransfer {
        match self {
            Self::Clipboard(value) | Self::LibraryDrop(value) | Self::ProjectDrop(value) => value,
        }
    }

    fn valid(&self, cx: &App) -> bool {
        match self {
            Self::Clipboard(value) => library_transfer::is_current(value, cx),
            Self::LibraryDrop(value) | Self::ProjectDrop(value) => value.valid(cx),
        }
    }
}

impl EventEmitter<Transfer> for MixerPanel {}

impl MixerPanel {
    pub(super) fn new_effect(
        &self,
        chain: Chain,
        scope: &Scope,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if scope.current(self, window, cx)
            && !self.project.read(cx).prompt_active()
            && let Some(channel) = self
                .state
                .as_ref()
                .and_then(|s| s.mixer.channels.get(chain.channel))
        {
            cx.emit(NewEffect {
                scope: scope.clone(),
                input: self.draft_id(),
                channel: channel.id.clone(),
                tap: chain.tap,
            });
        }
    }

    pub(super) fn selected_in(&self, chain: Chain) -> Option<&blue_data::project::MixerEntry> {
        let id = self.selected.as_ref()?;
        chain
            .entries(&self.state.as_ref()?.mixer)
            .iter()
            .find(|e| e.id == *id)
    }

    fn uses_local_clipboard(&self, cx: &App) -> bool {
        // A local effect copy still needs to prove that every original
        // routing target exists with the same project identity.
        !library_transfer::has_clipboard_value(cx)
            || (self
                .local_library_copy
                .as_ref()
                .is_some_and(|value| library_transfer::is_current(value, cx))
                && matches!(
                    self.project.read(cx).mixer_clipboard(),
                    Some(MixerClipboard::Effect(_))
                ))
    }

    pub(super) fn library_clipboard(&self, cx: &App) -> Option<LibraryTransfer> {
        if self.uses_local_clipboard(cx) {
            None
        } else {
            library_transfer::current(cx)
        }
    }

    fn accepts_library_effect(&self, value: &LibraryTransfer, cx: &App) -> bool {
        value.kind == LibraryType::Effect
            && self
                .stamp(cx)
                .is_some_and(|stamp| value.can_paste_into(&stamp.document))
    }

    pub(super) fn can_paste(&self, channel: &MixerChannel, cx: &App) -> bool {
        if !self.uses_local_clipboard(cx) {
            return self.library_clipboard(cx).is_some_and(|value| {
                self.accepts_library_effect(&value, cx)
                    && self.project.read(cx).history().is_some_and(|history| {
                        history
                            .document()
                            .library_effect_transfer(&value.xml)
                            .is_ok()
                    })
            });
        }
        match self.project.read(cx).mixer_clipboard() {
            Some(MixerClipboard::Effect(_)) => true,
            Some(MixerClipboard::Send(send)) => {
                channel.kind != MixerChannelKind::Master
                    && channel
                        .output_choices
                        .iter()
                        .any(|target| target.id == send.destination() && target.issue.is_none())
            }
            None => false,
        }
    }

    pub(super) fn transfer(
        &self,
        chain: Chain,
        scope: &Scope,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == Action::Paste && !self.uses_local_clipboard(cx) {
            if let Some(value) = self.library_clipboard(cx) {
                self.paste_library_clipboard(chain, scope, value, window, cx);
            }
            return;
        }
        self.transfer_local(chain, scope, action, window, cx);
    }

    pub(super) fn transfer_local(
        &self,
        chain: Chain,
        scope: &Scope,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return;
        }
        let selected = self.selected_in(chain);
        if action == Action::Paste {
            if !self.uses_local_clipboard(cx) || self.project.read(cx).mixer_clipboard().is_none() {
                return;
            }
        } else if selected.is_none_or(|e| e.kind == MixerEntryKind::Send && action == Action::Cut) {
            return;
        }
        cx.emit(Transfer {
            scope: scope.clone(),
            action,
            chain,
            anchor: selected.map(|e| Anchor::After(e.id.clone())),
            library: None,
        });
    }

    pub(super) fn paste_library_clipboard(
        &self,
        chain: Chain,
        scope: &Scope,
        value: LibraryTransfer,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.paste_library(
            chain,
            scope,
            self.selected_in(chain)
                .map(|entry| Anchor::After(entry.id.clone())),
            LibraryPaste::Clipboard(value),
            window,
            cx,
        );
    }

    pub(super) fn paste_library_before_selection(
        &self,
        chain: Chain,
        scope: &Scope,
        value: LibraryTransfer,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.selected_in(chain) {
            self.paste_library(
                chain,
                scope,
                Some(Anchor::Before(entry.id.clone())),
                LibraryPaste::Clipboard(value),
                window,
                cx,
            );
        }
    }

    fn paste_library(
        &self,
        chain: Chain,
        scope: &Scope,
        anchor: Option<Anchor>,
        library: LibraryPaste,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if scope.current(self, window, cx)
            && !self.project.read(cx).prompt_active()
            && self.accepts_library_effect(library.value(), cx)
            && library.valid(cx)
        {
            cx.emit(Transfer {
                scope: scope.clone(),
                action: Action::Paste,
                chain,
                anchor,
                library: Some(library),
            });
        }
    }

    pub(super) fn entry_drag(
        &self,
        element: Stateful<Div>,
        chain: Chain,
        entry: &blue_data::project::MixerEntry,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let view = cx.weak_entity();
        let target = entry.id.clone();
        let scope = scope.clone();
        let row = super::RowMove::new(view.clone(), scope.clone(), target.clone(), chain);
        let name = entry.name.clone();
        let send = entry.send.is_some();
        let mut drag = ProjectDrag::new(LibraryType::Effect, name.clone(), move |window, cx| {
            // Only effect rows also offer a detached copy to the library.
            if send {
                return None;
            }
            let panel = view.upgrade()?;
            let panel = panel.read(cx);
            let owner = panel.owner.upgrade()?;
            if !scope.current(panel, window, cx) || owner.read(cx).effect_dirty(cx) {
                return None;
            }
            let project = panel.project.read(cx);
            if !project.can_set_range(cx) {
                return None;
            }
            let effect = project.history()?.document().copy_effect(&target).ok()?;
            let host = window.window_handle();
            let source = view.clone();
            let captured = scope.clone();
            Some(
                LibraryTransfer::detached(LibraryType::Effect, name.clone(), effect.xml()).guarded(
                    move |cx| {
                        source
                            .upgrade()
                            .is_some_and(|panel| captured.live(panel.read(cx), host, cx))
                    },
                ),
            )
        });
        drag.mixer_row = Some(row);
        element.on_drag(drag, ProjectDrag::start)
    }

    fn report_stale_drop(&self, from: &Scope, window: &mut Window, cx: &mut App) {
        if Scope::new(self, window, cx)
            .is_some_and(|now| now.same_document(from) && now.current(self, window, cx))
        {
            file_drop::refuse(file_drop::CHANGED, window, cx);
        }
    }

    pub(super) fn effect_library_drop(
        &self,
        element: Stateful<Div>,
        chain: Chain,
        anchor: Option<(usize, String)>,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let row = anchor.as_ref().map(|(index, _)| *index);
        let anchor = anchor.map(|(_, target)| target);
        let view = cx.weak_entity();
        let destination = view.clone();
        let drop_scope = scope.clone();
        let hover_scope = scope.clone();
        let validate = {
            let scope = scope.clone();
            move |value: &LibraryTransfer, window: &Window, cx: &App| {
                value.kind == LibraryType::Effect
                    && value.valid(cx)
                    && view.upgrade().is_some_and(|panel| {
                        let panel = panel.read(cx);
                        scope.current(panel, window, cx)
                            && panel.accepts_library_effect(value, cx)
                            && panel.project.read(cx).can_set_range(cx)
                    })
            }
        };
        let hover = {
            let view = cx.weak_entity();
            let validate = validate.clone();
            move |style: StyleRefinement, value: &LibraryTransfer, window: &Window, cx: &App| {
                if validate(value, window, cx)
                    && let Some(panel) = view.upgrade()
                    && let Some(slot) = panel.read(cx).drop_slot(chain, row, window)
                {
                    super::moves::drop_indicator(style, row, slot)
                } else {
                    style
                }
            }
        };
        let direct_hover = hover.clone();
        let file_anchor = anchor.clone();
        let dispatch = {
            let scope = scope.clone();
            move |panel: &mut Self,
                  source: LibraryPaste,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                if !scope.current(panel, window, cx) {
                    return;
                }
                let Some(slot) = panel.drop_slot(chain, row, window) else {
                    return;
                };
                let anchor = anchor.clone().map(|id| {
                    if row == Some(slot) {
                        Anchor::Before(id)
                    } else {
                        Anchor::After(id)
                    }
                });
                panel.paste_library(chain, &scope, anchor, source, window, cx);
            }
        };
        let drag_dispatch = dispatch.clone();
        let file_scope = scope.clone();
        let element = file_drop::on_files(element, cx, move |panel, dragged, window, cx| {
            if !file_scope.current(panel, window, cx) {
                panel.report_stale_drop(&file_scope, window, cx);
                return;
            }
            let scope = file_scope.clone();
            let anchor = file_anchor.clone().map(Anchor::After);
            file_drop::load(
                dragged,
                window,
                cx,
                |path| file_drop::read_text(path, EFFECT_FILES),
                move |panel, name, result, window, cx| {
                    // The paste path checks the XML and reports other content.
                    if !scope.current(panel, window, cx) {
                        panel.report_stale_drop(&scope, window, cx);
                        return;
                    }
                    if panel.project.read(cx).prompt_active() {
                        return file_drop::refuse(file_drop::PENDING, window, cx);
                    }
                    match result {
                        Ok(xml) if xml.trim().is_empty() => {
                            files::alert("The file holds no effect.", window, cx);
                        }
                        Ok(xml) => {
                            let value = LibraryTransfer::detached(LibraryType::Effect, name, xml);
                            panel.paste_library(
                                chain,
                                &scope,
                                anchor,
                                LibraryPaste::LibraryDrop(value),
                                window,
                                cx,
                            );
                        }
                        Err(error) => files::alert(&error, window, cx),
                    }
                },
            );
        });
        element
            // GPUI delivers a drop for any mouse-up. An auxiliary click
            // during a drag must never publish the pending move.
            .capture_any_mouse_up(|event, window, cx| {
                if event.button != MouseButton::Left && cx.has_active_drag() {
                    cx.stop_active_drag(window);
                }
            })
            .can_drop(move |data, window, cx| {
                // Internal rows never fall back to a paste, even if they
                // have a valid effect copy for the library.
                if let Some(source) = data
                    .downcast_ref::<ProjectDrag>()
                    .and_then(|drag| drag.mixer_row.as_ref())
                {
                    return source.current(&destination, &drop_scope, window, cx);
                }
                if let Some(drag) = data.downcast_ref::<ProjectDrag>()
                    && drag
                        .mixer_destination
                        .get()
                        .is_some_and(|scope| scope != &drop_scope)
                {
                    return false;
                }
                // A dropped file is read and checked after its release.
                file_drop::paths(data).is_some()
                    || library_transfer::drag_value(data, cx)
                        .is_some_and(|value| validate(value, window, cx))
            })
            .drag_over::<FileDrag>(|style, drag, _, _| {
                effect_file_style(style, std::slice::from_ref(&drag.0.path))
            })
            .drag_over::<ExternalPaths>(|style, dropped, _, _| {
                effect_file_style(style, dropped.paths())
            })
            .drag_over::<LibraryTransfer>(move |style, value, window, cx| {
                direct_hover(style, value, window, cx)
            })
            .drag_over::<ProjectDrag>(move |style, drag, window, cx| {
                if let Some(source) = &drag.mixer_row {
                    return source.indicator(style, chain, row, window, cx);
                }
                if let Some(value) = library_transfer::drag_value(drag, cx) {
                    // can_drop runs on non-hovered rows too. Capture only
                    // when GPUI actually paints this drag over the chain.
                    drag.mixer_destination.get_or_init(|| hover_scope.clone());
                    hover(style, value, window, cx)
                } else {
                    style
                }
            })
            .on_drop(
                cx.listener(move |panel, value: &LibraryTransfer, window, cx| {
                    dispatch(panel, LibraryPaste::LibraryDrop(value.clone()), window, cx);
                }),
            )
            .on_drop(cx.listener(move |panel, drag: &ProjectDrag, window, cx| {
                if let Some(source) = &drag.mixer_row {
                    return source.release(panel, chain, row, window, cx);
                }
                if let Some(value) = drag.transfer() {
                    let source = match drag.origin {
                        DragOrigin::Project => LibraryPaste::ProjectDrop(value),
                        DragOrigin::UserLibrary => LibraryPaste::LibraryDrop(value),
                    };
                    drag_dispatch(panel, source, window, cx);
                }
            }))
    }

    pub(in crate::workbench) fn follow_insert_creation(
        &mut self,
        channel: &str,
        tap: MixerTap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh(cx);
        let Some(state) = &self.state else { return };
        let Some(channel) = state.mixer.channels.iter().position(|ch| ch.id == channel) else {
            return;
        };
        let chain = Chain { channel, tap };
        if let Some(last) = chain.entries(&state.mixer).last() {
            self.reveal_entry(&last.id.clone(), window, cx);
        }
    }
}

const EFFECT_FILES: &[&str] = &["xml", "effect"];

fn effect_file_style(style: StyleRefinement, dragged: &[std::path::PathBuf]) -> StyleRefinement {
    if file_drop::offers(dragged, EFFECT_FILES) {
        style
            .border_b_2()
            .border_color(rgb(crate::style::palette::PRIMARY))
    } else {
        style
    }
}

impl Workbench {
    pub(in crate::workbench) fn bind_mixer_transfers(
        panel: PanelId,
        view: &Entity<MixerPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        [
            Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &NewEffect, window, cx| {
                    let current = |this: &Self, window: &mut Window, cx: &mut App| {
                        this.mixer_scope_current(panel, view, &request.scope, window, cx)
                            && request.current(view.read(cx), this.panel_window(panel, cx), cx)
                    };
                    if request.input != view.read(cx).draft_id()
                        || !current(this, window, cx)
                        || !this.project_accepts_editor_edits(window, cx)
                        || !this.settle_timeline_edits(window, cx)
                        || !current(this, window, cx)
                    {
                        return;
                    }
                    let Playback::Project(project) = &this.playback else {
                        return;
                    };
                    let owner = cx.weak_entity();
                    this.in_panel_window(panel, window, cx, |win, cx| {
                        effects::definition::open_new(
                            owner,
                            project.clone(),
                            request.clone(),
                            win,
                            cx,
                        )
                    });
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &Transfer, window, cx| {
                    this.transfer_entry(panel, view, request, window, cx)
                },
            ),
        ]
    }

    fn transfer_entry(
        &mut self,
        panel: PanelId,
        view: &Entity<MixerPanel>,
        request: &Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = |this: &Self, window: &mut Window, cx: &mut App| {
            this.mixer_scope_current(panel, view, &request.scope, window, cx)
                && (matches!(
                    request.library,
                    Some(LibraryPaste::LibraryDrop(_) | LibraryPaste::ProjectDrop(_))
                ) || view.read(cx).selected_in(request.chain).map(|e| &e.id)
                    == request.anchor.as_ref().map(Anchor::id))
                && request
                    .library
                    .as_ref()
                    .is_none_or(|source| source.valid(cx))
        };
        // Never take a stale snapshot or turn a rejected cut into the
        // publication of an unrelated field (which would also erase redo).
        if !current(self, window, cx)
            || !self.project_accepts_editor_edits(window, cx)
            || !self.allow_publication(super::super::EditOwner::MixerControl, window, cx)
        {
            return;
        }
        let project = view.read(cx).project.clone();
        let library_effect = if let Some(source) = &request.library {
            let Some(history) = project.read(cx).history() else {
                return;
            };
            let document = history.document();
            let transfer = match source {
                LibraryPaste::ProjectDrop(value) => document.detached_effect_transfer(&value.xml),
                _ => document.library_effect_transfer(&source.value().xml),
            };
            match transfer {
                Ok(effect) => Some(effect),
                Err(error) => {
                    return files::alert(&CommandError::Edit(error).to_string(), window, cx);
                }
            }
        } else {
            None
        };
        if !self.settle_timeline_edits(window, cx) || !current(self, window, cx) {
            return;
        }
        let chain = request.chain;
        let Some(state) = &view.read(cx).state else {
            return;
        };
        let Some(channel) = state.mixer.channels.get(chain.channel) else {
            return;
        };
        let entries = chain.entries(&state.mixer);
        let target = request.anchor.as_ref().map(Anchor::id);
        let (index, selected) = if let Some(id) = target {
            let Some((row, entry)) = entries
                .iter()
                .enumerate()
                .find(|(_, entry)| entry.id == *id)
            else {
                // A missing anchor never becomes an append.
                return;
            };
            let offset = usize::from(matches!(request.anchor, Some(Anchor::After(_))));
            (row + offset, Some(entry))
        } else {
            (entries.len(), None)
        };
        let is_send = selected.is_some_and(|entry| entry.kind == MixerEntryKind::Send);
        let name = selected.map(|entry| entry.name.clone());
        let op = match request.action {
            Action::Cut | Action::Copy => {
                let Some(target) = target else {
                    return;
                };
                let Some(history) = project.read(cx).history() else {
                    return;
                };
                if is_send {
                    if request.action == Action::Cut {
                        return;
                    }
                    let send = match history.document().copy_send(target) {
                        Ok(send) => send,
                        Err(error) => {
                            return files::alert(
                                &CommandError::Edit(error).to_string(),
                                window,
                                cx,
                            );
                        }
                    };
                    project.update(cx, |p, _| p.set_mixer_clipboard(MixerClipboard::Send(send)));
                    library_transfer::clear(cx);
                    return;
                }
                let effect = match history.document().copy_effect(target) {
                    Ok(effect) => effect,
                    Err(error) => {
                        return files::alert(&CommandError::Edit(error).to_string(), window, cx);
                    }
                };
                if request.action == Action::Cut {
                    let remove = request.scope.operation(MixerEdit::RemoveEntry {
                        target: target.clone(),
                    });
                    let cmd =
                        crate::project::Command::Operation(Box::new(remove), "Cut Project Effect");
                    if !self.apply_project_command(cmd, window, cx) {
                        return;
                    }
                }
                if request.action == Action::Copy {
                    let Some(name) = name else {
                        return;
                    };
                    let Some(stamp) = view.read(cx).stamp(cx) else {
                        return;
                    };
                    let resource =
                        LibraryTransfer::detached(LibraryType::Effect, name, effect.xml())
                            .restrict_project_paste(stamp.document);
                    view.update(cx, |view, _| {
                        view.local_library_copy = Some(resource.clone())
                    });
                    library_transfer::copy(resource, cx);
                } else {
                    // A project cut remains in its existing local clipboard.
                    library_transfer::clear(cx);
                }
                project.update(cx, |p, _| {
                    p.set_mixer_clipboard(MixerClipboard::Effect(effect))
                });
                return;
            }
            Action::Duplicate => {
                let Some(target) = target else {
                    return;
                };
                if is_send {
                    MixerEdit::DuplicateSend {
                        target: target.clone(),
                    }
                } else {
                    MixerEdit::DuplicateEffect {
                        target: target.clone(),
                    }
                }
            }
            Action::Paste => {
                if let Some(effect) = library_effect {
                    match &request.anchor {
                        Some(Anchor::Before(before)) => MixerEdit::PasteEffectBefore {
                            channel: channel.id.clone(),
                            tap: chain.tap,
                            before: before.clone(),
                            effect,
                        },
                        _ => MixerEdit::PasteEffect {
                            channel: channel.id.clone(),
                            tap: chain.tap,
                            after: target.cloned(),
                            effect,
                        },
                    }
                } else {
                    match project.read(cx).mixer_clipboard() {
                        Some(MixerClipboard::Effect(effect)) => MixerEdit::PasteEffect {
                            channel: channel.id.clone(),
                            tap: chain.tap,
                            after: target.cloned(),
                            effect: effect.clone(),
                        },
                        Some(MixerClipboard::Send(send)) => MixerEdit::PasteSend {
                            channel: channel.id.clone(),
                            tap: chain.tap,
                            after: target.cloned(),
                            send: send.clone(),
                        },
                        None => return,
                    }
                }
            }
        };
        if self.apply_project_command(request.scope.operation(op).into(), window, cx) {
            self.in_panel_window(panel, window, cx, |window, cx| {
                view.update(cx, |v, cx| {
                    v.refresh(cx);
                    let target = v
                        .state
                        .as_ref()
                        .and_then(|s| chain.entries(&s.mixer).get(index))
                        .map(|e| e.id.clone());
                    if let Some(target) = target {
                        v.reveal_entry(&target, window, cx);
                    }
                });
            });
        }
    }
}
