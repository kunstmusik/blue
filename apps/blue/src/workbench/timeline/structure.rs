//! A score context menu captures a keyed target and revision at the press.
//! Only its current choice can publish; navigation and competing presses
//! revoke it. GPUI Kit owns the popup, dismissal, and focus restoration.
mod headers;
mod select;
mod transforms;

use super::*;
use crate::style::popup;
use crate::workbench::PanelKey;
use crate::workbench::clips::{Drag as ClipsDrag, transfer as clips_transfer};
use crate::workbench::library_transfer::{self, ProjectDrag, Transfer};
use crate::workbench::{file_drop, file_manager::FileDrag};
use blue_data::project::{FreezeMode, StructureEdit};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(super) struct StructureScope {
    mode: curves::ScoreMode,
    pub(super) host: AnyWindowHandle,
    root: EntityId,
    inspected: Option<PlacementKey>,
    pub(super) document: String,
    pub(super) revision: u32,
    path: Vec<PlacementKey>,
    pub(super) axis: Axis,
    selection: Rc<[String]>,
    inspected_clip: Option<String>,
    headers: Option<Rc<HashSet<LayerKey>>>,
}

#[derive(Clone)]
pub(in crate::workbench) struct FreezeRequest {
    pub(in crate::workbench) items: Vec<(String, FreezeMode)>,
    scope: StructureScope,
}

pub(super) enum StructureMenu {
    Pattern(LayerKey),
    Header(LayerKey),
    Spacer(String),
    Layer {
        layer: String,
        pattern: bool,
        piano: bool,
        poly: bool,
        track: bool,
    },
    Object {
        target: String,
        eligible: bool,
        removable: bool,
        poly_layer: Option<String>,
    },
    TrackClip {
        target: String,
    },
}

enum Choices {
    Pattern(pattern_transfer::Target),
    Header(LayerKey),
    Spacer(String),
    Create(
        Vec<(&'static str, StructureEdit)>,
        Vec<(&'static str, ScoreClipboardRequest)>,
        Option<(String, f64)>,
        select::BlankSelection,
    ),
    Object {
        targets: Vec<String>,
        copyable: bool,
        removable: bool,
        transforms: Option<transforms::SelectionMenu>,
    },
    TrackClip {
        target: String,
        transforms: Option<transforms::SelectionMenu>,
    },
    Arrange(transforms::SelectionMenu),
}

pub(super) struct OpenMenu {
    popup: WeakEntity<PopupMenu>,
    pub(super) targets: Vec<String>,
    scope: StructureScope,
    bounds: Bounds<Pixels>,
    offset: Point<Pixels>,
    rem: Pixels,
    previous: Option<FocusHandle>,
    _dismiss: Subscription,
}

#[cfg(test)]
impl OpenMenu {
    pub(super) fn previous_focus(&self) -> Option<&FocusHandle> {
        self.previous.as_ref()
    }
}

impl Timeline {
    pub(super) fn structure_host_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        self.objective_measurement = None;
        // Pending actions can outlive the popup. A layout transition revokes
        // their captured generation even if the original frame later returns.
        if self.structure_popup.is_none() {
            self.advance_structure_generation();
        }
        self.cells.host_changed(host);
        self.audio_picker.host_changed(host);
        self.height_host_changed(host, cx);
        if self
            .stroke
            .as_ref()
            .is_some_and(|stroke| Some(stroke.scope.host) != host)
        {
            self.cancel_stroke(cx);
        }
        if self
            .audio_gesture
            .as_ref()
            .is_some_and(|gesture| Some(gesture.host()) != host)
        {
            self.cancel_audio_gesture(cx);
        }
        if self
            .structure_popup
            .as_ref()
            .is_some_and(|p| Some(p.scope.host) != host)
        {
            self.advance_structure_generation();
            if let Some(open) = self.structure_popup.take() {
                cx.defer(move |cx| {
                    let _ = open.popup.update(cx, |_, cx| cx.emit(DismissEvent));
                });
                cx.notify();
            }
        }
    }

    // Keep the trigger in place during playback. An external scroll, zoom,
    // layout or project change must also revoke a hidden Kit popup.
    pub(super) fn open_menu_axis(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Axis> {
        let open = self.structure_popup.as_ref()?;
        let popup = open.popup.upgrade();
        if popup.is_some()
            && self.structure_current(&open.scope, window, cx)
            && open.rem == window.rem_size()
            && open.bounds == self.scroll.bounds()
            && open.offset == self.scroll.offset()
        {
            return Some(open.scope.axis);
        }
        let open = self.structure_popup.take()?;
        self.advance_structure_generation();
        // Restore while the previous frame still contains the menu's focus
        // path. Unmounting its trigger invokes the window's lost-focus
        // fallback before deferred work can inspect that path.
        let popup = popup?;
        if popup.focus_handle(cx).contains_focused(window, cx)
            && let Some(previous) = open.previous
        {
            window.focus(&previous, cx);
        }
        window.defer(cx, move |_, cx| {
            popup.update(cx, |_, cx| cx.emit(DismissEvent));
        });
        None
    }

    pub(super) fn structure_scope(
        &self,
        allowed: bool,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> Option<StructureScope> {
        if !self.placement_mode() || !allowed {
            return None;
        }
        self.header_scope(paint, cx)
    }

    pub(super) fn header_scope(
        &self,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> Option<StructureScope> {
        let project = self.project.read(cx);
        let transport = project.transport().filter(|_| project.can_set_range(cx))?;
        Some(StructureScope {
            mode: self.curves.mode,
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            path: self.path.clone(),
            axis: paint.axis,
            selection: paint.selection.clone(),
            inspected_clip: project.selected_track_clip().map(str::to_owned),
            headers: None,
            host: paint.host,
            root: paint.root?,
            inspected: project.inspected_object().cloned(),
        })
    }

    pub(super) fn structure_current(
        &self,
        scope: &StructureScope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.curve_host(window, cx) && self.structure_context_current(scope, window, cx)
    }

    /// The window still shows the Score of the document a drag started on.
    pub(super) fn drop_document_current(
        &self,
        scope: &StructureScope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.curve_host(window, cx)
            && scope.host == window.window_handle()
            && Some(scope.root) == crate::window_content_id(window, cx)
            && self
                .project
                .read(cx)
                .transport()
                .is_some_and(|t| t.patch.document == scope.document)
    }

    /// Whether a drop may still edit, saying why not while its document shows.
    /// The selection may have changed meanwhile.
    pub(super) fn accept_drop(
        &self,
        scope: &StructureScope,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.drop_document_current(scope, window, cx) {
            return false;
        }
        let project = self.project.read(cx);
        let message = if self.path != scope.path
            || project
                .transport()
                .is_none_or(|t| t.patch.revision != scope.revision)
        {
            crate::workbench::file_drop::SCORE_CHANGED
        } else if !project.can_set_range(cx)
            || self.inline_draft_blocked(cx)
            || self.owner.upgrade().is_some_and(|owner| {
                let owner = owner.read(cx);
                owner.picking || owner.competing_project_draft(cx)
            })
        {
            crate::workbench::file_drop::PENDING
        } else {
            return true;
        };
        crate::workbench::file_drop::refuse(message, window, cx);
        false
    }

    fn structure_context_current(&self, scope: &StructureScope, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.curves.mode == scope.mode
            && scope.host == window.window_handle()
            && Some(scope.root) == crate::window_content_id(window, cx)
            && project.inspected_object() == scope.inspected.as_ref()
            && self.path == scope.path
            && self.gesture.is_none()
            && self.marker_activity.is_none()
            && self.placement.is_none()
            && self.layer_activity.is_none()
            && scope
                .headers
                .as_deref()
                .is_none_or(|keys| keys == &self.layer_selection.keys)
            && project.score_selection() == scope.selection.as_ref()
            && project.selected_track_clip() == scope.inspected_clip.as_deref()
            && project.can_set_range(cx)
            && project.transport().is_some_and(|t| {
                t.patch.document == scope.document && t.patch.revision == scope.revision
            })
    }

    fn freeze_mode(&self, target: &str, window: &Window, cx: &App) -> Option<FreezeMode> {
        if !window
            .root::<gpui_kit::component::Root>()
            .flatten()
            .is_some_and(|root| {
                crate::window_content(root.read(cx), cx)
                    .downcast::<crate::workbench::Workbench>()
                    .is_ok()
            })
        {
            return None;
        }
        self.project
            .read(cx)
            .history()?
            .document()
            .freeze_mode(target)
            .ok()
    }

    pub(in crate::workbench) fn freeze_current(
        &self,
        request: &FreezeRequest,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.structure_context_current(&request.scope, window, cx)
    }

    fn choose_structure(
        &mut self,
        scope: &StructureScope,
        generation: u64,
        op: StructureEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.structure_generation != generation || !self.structure_current(scope, window, cx) {
            return;
        }
        self.advance_structure_generation();
        if let Some(history) = self.project.read(cx).history() {
            cx.emit(ProjectOperation::Structure(
                history.document().structure_patch(op),
            ));
        }
    }

    pub(super) fn group_banner(
        &self,
        index: usize,
        section: &Section<'_>,
        processors_editable: bool,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> Div {
        let sound = section.kind == SectionKind::Poly;
        let label = if section.name.trim().is_empty() {
            section.kind.label().to_owned()
        } else if sound {
            section.name.to_owned()
        } else {
            format!("{}  ·  {}", section.kind.label(), section.name)
        };
        let group = self.path.is_empty().then(|| &self.groups[index]);
        let name = div()
            .id(("group-name", index))
            .debug_selector(move || format!("timeline-group-name-{index}"))
            .flex_1()
            .min_w_0()
            .truncate()
            .blue_text(TextRole::Callout)
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(if sound {
                palette::MUTED
            } else {
                palette::LAYER_TEXT
            }))
            .child(crate::style::measured(label.clone()))
            .when_some(group.filter(|_| sound), |el, group| {
                let key = group.key.clone();
                let generation = self.structure_generation;
                el.when_some(self.structure_scope(true, paint, cx), |el, scope| {
                    el.cursor_pointer()
                        .aria_label(format!("Double-click to rename {label}"))
                        .tooltip(move |window, cx| {
                            crate::style::hint(format!("Double-click to rename {label}"))
                                .build(window, cx)
                        })
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.click_count() == 2
                                && this.structure_generation == generation
                                && this.structure_current(&scope, window, cx)
                                && this.audio_gesture.is_none()
                                && this.timing_rows.drag_axis().is_none()
                                && this.structure_popup.is_none()
                            {
                                this.rename_group(key.clone(), window, cx);
                            }
                        }))
                })
            });
        div()
            .debug_selector(move || format!("timeline-group-banner-{index}"))
            .h(rems(ROW))
            .flex_none()
            .flex()
            .items_center()
            .bg(rgb(if sound {
                palette::FIELD_BACKGROUND
            } else {
                palette::SURFACE
            }))
            .pl(unit(8.))
            .pr(unit(4.))
            .gap(unit(4.))
            .child(name)
            .when_some(group, |el, group| {
                el.children(self.group_processor_control(group, processors_editable, cx))
            })
    }

    pub(super) fn group_spacers(
        &self,
        index: usize,
        count: usize,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> (Div, Stateful<Div>) {
        use gpui_kit::component::{Icon, IconName};

        let owner = self
            .path
            .last()
            .map(PlacementKey::to_opaque_id)
            .unwrap_or_else(|| self.groups[index].key.to_opaque_id());

        let id = SharedString::from(format!("timeline-add-layer-{index}"));
        let spacer = || div().flex_none().w_full().h(unit(20.));
        let add = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .id(SharedString::from(owner.clone()))
            .debug_selector(move || format!("timeline-add-layer-{index}"))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .text_color(rgb(palette::MUTED))
            .when_some(self.structure_scope(true, paint, cx), |el, scope| {
                let edit = StructureEdit::AddLayer {
                    group: owner.clone(),
                    index: count,
                };
                let generation = self.structure_generation;
                el.group(id.clone())
                    .cursor_pointer()
                    .aria_label("Double-click to add a layer")
                    .tooltip(|window, cx| {
                        crate::style::hint("Double-click to add a layer").build(window, cx)
                    })
                    .child(
                        div()
                            .invisible()
                            .group_hover(id, |style| style.visible())
                            .child(Icon::new(IconName::Plus).size(unit(14.))),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2
                            && this.audio_gesture.is_none()
                            && this.timing_rows.drag_axis().is_none()
                            && this.structure_popup.is_none()
                        {
                            this.choose_structure(&scope, generation, edit.clone(), window, cx);
                        }
                    }))
            });
        let add = if let Some(scope) = self.structure_scope(true, paint, cx) {
            self.structure_menu(add, &scope, StructureMenu::Spacer(owner), cx)
        } else {
            add.into_any_element()
        };
        let header = spacer()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .child(add);
        // Only the header appends. The matching canvas gap keeps blank-area selection.
        let canvas = self.background_input(
            spacer()
                .id(("timeline-group-gap", index))
                .debug_selector(move || format!("timeline-group-gap-{index}"))
                .border_t_1()
                .border_color(rgba(palette::DIVIDER)),
            paint.axis,
            None,
            paint.layout,
            cx,
        );
        (header, canvas)
    }

    pub(super) fn library_drop_target(
        &self,
        el: Stateful<Div>,
        scope: &StructureScope,
        layer: String,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let timeline = cx.weak_entity();
        let validate = scope.clone();
        let drop_layer = layer.clone();
        let validate_layer = layer.clone();
        let accepts = move |data: &dyn std::any::Any, window: &mut Window, cx: &mut App| {
            // Files are checked when released, so a refusal can be explained.
            if file_drop::paths(data).is_some() {
                return true;
            }
            let Some(timeline) = timeline.upgrade() else {
                return false;
            };
            let timeline = timeline.read(cx);
            timeline.structure_current(&validate, window, cx)
                && (library_transfer::drag_value(data, cx)
                    .is_some_and(|value| timeline.accepts_library_paste(value, cx))
                    || data.downcast_ref::<ClipsDrag>().is_some_and(|drag| {
                        timeline
                            .clip_drop_source(drag, &validate_layer, window, cx)
                            .is_some()
                    }))
        };
        let hover_direct = accepts.clone();
        let hover_project = accepts.clone();
        let hover_clips = accepts.clone();
        let scope = scope.clone();
        let clips_scope = scope.clone();
        let drop = move |this: &mut Self,
                         value: &Transfer,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            if this.structure_current(&scope, window, cx)
                && let Some(point) = this.paste_point(
                    scope.axis,
                    layer.clone(),
                    window.mouse_position().x,
                    window,
                    cx,
                )
                && let Some(request) = this.library_paste(&point, value.clone(), false, window, cx)
            {
                this.clipboard_command(request, vec![], cx);
            }
        };
        let drop_project = drop.clone();
        let (file_scope, file_layer) = (clips_scope.clone(), drop_layer.clone());
        let axis = file_scope.axis;
        let el = file_drop::on_files_at(
            el,
            cx,
            move |this: &mut Self, paths, window, cx| {
                let point = this.paste_point(
                    axis,
                    file_layer.clone(),
                    window.mouse_position().x,
                    window,
                    cx,
                );
                let token = file_drop::offers(paths, super::files::RECORDING)
                    .then(|| this.audio_picker.begin(window.window_handle()));
                (point, token)
            },
            move |this, dragged, target, window, cx| {
                this.drop_files(&file_scope, dragged, target, window, cx)
            },
        )
        .drag_over::<FileDrag>(|style, drag, _, _| {
            let offered = std::slice::from_ref(&drag.0.path);
            library_drop_style(
                style,
                file_drop::offers(offered, super::files::SOUND_OBJECT),
            )
        })
        .drag_over::<ExternalPaths>(|style, dropped, _, _| {
            library_drop_style(
                style,
                file_drop::offers(dropped.paths(), super::files::SOUND_OBJECT),
            )
        });
        el.can_drop(accepts)
            .drag_over::<Transfer>(move |style, value, window, cx| {
                library_drop_style(style, hover_direct(value, window, cx))
            })
            .drag_over::<ProjectDrag>(move |style, value, window, cx| {
                library_drop_style(style, hover_project(value, window, cx))
            })
            .drag_over::<ClipsDrag>(move |style, value, window, cx| {
                library_drop_style(style, hover_clips(value, window, cx))
            })
            .on_drop(cx.listener(move |this, drag: &ClipsDrag, window, cx| {
                if !this.structure_current(&clips_scope, window, cx) {
                    return;
                }
                let Some((origin, drag, placement)) =
                    this.clip_drop_source(drag, &drop_layer, window, cx)
                else {
                    return;
                };
                let Some(transport) = this.project.read(cx).transport() else {
                    return;
                };
                let beat = this.creation_beat(
                    clips_scope.axis,
                    transport,
                    window.mouse_position().x,
                    window,
                );
                clips_transfer::place(origin, Some(drag), placement, Some(beat), window, cx);
            }))
            .on_drop(cx.listener(drop))
            .on_drop(cx.listener(move |this, value: &ProjectDrag, window, cx| {
                if let Some(value) = value.transfer() {
                    drop_project(this, &value, window, cx);
                }
            }))
    }

    fn clip_drop_source(
        &self,
        drag: &ClipsDrag,
        layer: &str,
        window: &Window,
        cx: &App,
    ) -> Option<(
        clips_transfer::Origin,
        clips_transfer::Origin,
        clips_transfer::Placement,
    )> {
        if !self.path.is_empty() {
            return None;
        }
        let track = self.track_addresses.get(layer)?;
        let origin = clips_transfer::Origin::capture(
            self.owner.clone(),
            self.project.clone(),
            PanelKey::Score,
            window,
            cx,
        )?;
        let (source, placement) = drag.score_placement(&origin, track, cx)?;
        Some((origin, source, placement))
    }

    /// A root Track item can be copied, even where the Score selection can't.
    fn root_track_item(&self, target: &str) -> bool {
        self.groups
            .iter()
            .filter(|group| group.kind == "tracks")
            .flat_map(|group| &group.layers)
            .filter(|layer| self.track_addresses.contains_key(&layer.key.to_opaque_id()))
            .any(|layer| {
                layer.objects.iter().any(|object| {
                    object.target.as_deref() == Some(target) || object.key.to_opaque_id() == target
                }) || layer
                    .clips
                    .iter()
                    .any(|clip| clip.key.to_opaque_id() == target)
            })
    }

    pub(super) fn structure_menu(
        &self,
        el: Stateful<Div>,
        scope: &StructureScope,
        target: StructureMenu,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Capture the beat before GPUI defers menu construction. Store a
        // single-use request on this trigger so keyboard/other triggers can't
        // accidentally reuse a previous pointer position.
        let request = Rc::new(Cell::new(None));
        let pressed = request.clone();
        let menu_scope = scope.clone();
        let scope = scope.clone();
        let timeline = cx.weak_entity();
        let preview = self.placement.is_some() || self.stroke.is_some();
        // Capture before a focusable name can take focus from an inline
        // field. Consuming the bubble alone comes too late to prevent blur.
        let header = matches!(
            target,
            StructureMenu::Header(_) | StructureMenu::Spacer(_) | StructureMenu::Pattern(_)
        );
        let pattern = matches!(target, StructureMenu::Pattern(_));
        let keyboard = request.clone();
        el.when_some(
            match &target {
                StructureMenu::Header(key) => Some(key.clone()),
                _ => None,
            },
            |el, key| {
                el.capture_action(cx.listener(
                    move |s, _: &gpui_kit::component::menu::ShowContextMenu, _, cx| {
                        if s.layer_activity.is_none()
                            && !s.inline_draft_blocked(cx)
                            && s.structure_popup.is_none()
                        {
                            s.advance_structure_generation();
                            keyboard.set(Some((
                                s.structure_generation,
                                Choices::Header(key.clone()),
                                Some(Rc::new(s.layer_selection.keys.clone())),
                            )));
                        }
                    },
                ))
            },
        )
        .when(header, |el| {
            el.capture_any_mouse_down(cx.listener(move |s, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Right
                    && (s.layer_activity.is_some()
                        || s.marker_activity.is_some()
                        || s.inline_draft_blocked(cx)
                        || (pattern && s.pattern_draft_blocked(cx)))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |s, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                let _ = pressed.take();
                s.advance_structure_generation();
                let had_placement = s.placement.is_some() || s.stroke.is_some();
                s.cancel_placement(cx);
                if s.gesture.take().is_some() {
                    cx.notify();
                }
                if s.settle_timeline_draft_on_press(window, cx) {
                    return;
                }
                if s.marker_activity.take().is_some() {
                    cx.notify();
                }
                if had_placement || preview || !s.structure_current(&scope, window, cx) {
                    return;
                }
                let choices = match &target {
                    StructureMenu::Pattern(row) => {
                        let Some(target) = s.pattern_target(&scope, row, event.position, window)
                        else {
                            return;
                        };
                        s.cells.set_target(target.clone());
                        window.focus(&s.stroke_focus, cx);
                        Choices::Pattern(target)
                    }
                    StructureMenu::Header(key) => Choices::Header(key.clone()),
                    StructureMenu::Spacer(owner) => Choices::Spacer(owner.clone()),
                    StructureMenu::Layer {
                        layer,
                        pattern,
                        piano,
                        poly,
                        track,
                    } => {
                        let axis = scope.axis;
                        let raw = s.pointer_beat(axis, event.position.x, window);
                        let Some(point) =
                            s.paste_point(axis, layer.clone(), event.position.x, window, cx)
                        else {
                            return;
                        };
                        let start = point.start;
                        let mut requests = Vec::new();
                        if let Some(command) = s.paste_command(&point, window, cx) {
                            requests.push(("Paste", command));
                        }
                        if *poly && let Some(command) = s.paste_as_poly_command(&point, cx) {
                            requests.push(("Paste as PolyObject", command));
                        }
                        if let Some(command) = s.paste_bsb_command(&point, cx) {
                            requests.push(("Paste BSB As Machine", command));
                        }
                        let mut options = vec![(
                            "GenericScore",
                            StructureEdit::Create {
                                layer: layer.clone(),
                                start,
                            },
                        )];
                        if *pattern {
                            options.push((
                                "PatternObject",
                                StructureEdit::CreatePatternObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ));
                        }
                        if *piano {
                            options.push((
                                "PianoRoll",
                                StructureEdit::CreatePianoRoll {
                                    layer: layer.clone(),
                                    start,
                                },
                            ));
                        }
                        if *poly {
                            options.push((
                                "PolyObject",
                                StructureEdit::CreatePolyObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ));
                        }
                        options.push((
                            "Comment",
                            StructureEdit::CreateComment {
                                layer: layer.clone(),
                                start,
                            },
                        ));
                        if !*track {
                            options.push((
                                "AudioFile",
                                StructureEdit::CreateAudioFile {
                                    layer: layer.clone(),
                                    start,
                                },
                            ));
                        }
                        options.push((
                            "External",
                            StructureEdit::CreateExternal {
                                layer: layer.clone(),
                                start,
                            },
                        ));
                        options.extend([
                            (
                                "LineObject",
                                StructureEdit::CreateLineObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                            (
                                "ZakLineObject",
                                StructureEdit::CreateZakLineObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                            (
                                "JMask",
                                StructureEdit::CreateJMask {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                            (
                                "TrackerObject",
                                StructureEdit::CreateTrackerObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                            (
                                "Machine",
                                StructureEdit::CreateMachine {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                        ]);
                        options.extend([
                            (
                                "PythonObject",
                                StructureEdit::CreatePythonObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                            (
                                "JavaScriptObject",
                                StructureEdit::CreateJavaScriptObject {
                                    layer: layer.clone(),
                                    start,
                                },
                            ),
                        ]);
                        Choices::Create(
                            options,
                            requests,
                            track.then(|| (layer.clone(), start)),
                            select::BlankSelection::capture(s, layer.clone(), raw, window, cx),
                        )
                    }
                    // A mixed selection has one timing menu regardless of which
                    // member was pressed. Never fall back to editing just the hit.
                    StructureMenu::TrackClip { target } | StructureMenu::Object { target, .. }
                        if scope.selection.len() > 1
                            && scope.selection.contains(target)
                            && scope.selection.iter().any(|id| id.starts_with("clip:")) =>
                    {
                        let Some(actions) = s.selection_transforms(&scope.selection, None, cx)
                        else {
                            return;
                        };
                        Choices::Arrange(actions)
                    }
                    StructureMenu::TrackClip { target } => {
                        if !s.root_track_item(target) {
                            return;
                        }
                        Choices::TrackClip {
                            target: target.clone(),
                            transforms: s.selection_transforms(
                                std::slice::from_ref(target),
                                None,
                                cx,
                            ),
                        }
                    }
                    StructureMenu::Object {
                        target,
                        eligible,
                        removable,
                        poly_layer,
                    } => {
                        let selected = s.visible_selection(cx);
                        let targets = if selected.contains(target) {
                            if selected.len() != scope.selection.len() {
                                return;
                            }
                            selected
                        } else {
                            vec![target.clone()]
                        };
                        let transforms = eligible
                            .then(|| s.selection_transforms(&targets, poly_layer.clone(), cx))
                            .flatten();
                        let copyable = transforms.is_some()
                            || (targets.len() == 1 && s.root_track_item(target));
                        let removable = if targets.len() == 1 {
                            *removable
                        } else {
                            transforms
                                .as_ref()
                                .is_some_and(|selection| selection.removable)
                        };
                        Choices::Object {
                            targets,
                            transforms,
                            copyable,
                            removable,
                        }
                    }
                };
                let selection = matches!(choices, Choices::Header(_) | Choices::Spacer(_))
                    .then(|| Rc::new(s.layer_selection.keys.clone()));
                pressed.set(Some((s.structure_generation, choices, selection)));
            }),
        )
        .context_menu(move |menu, window, cx| {
            let Some((generation, choices, selection)) = request.take() else {
                return menu;
            };
            let mut menu_scope = menu_scope.clone();
            menu_scope.headers = selection;
            if !timeline.upgrade().is_some_and(|timeline| {
                let timeline = timeline.read(cx);
                timeline.structure_generation == generation
                    && timeline.structure_current(&menu_scope, window, cx)
            }) {
                return menu;
            }
            let popup = cx.entity();
            let _ = timeline.update(cx, |s, cx| {
                let dismiss = cx.subscribe(&popup, |s, menu, _: &DismissEvent, cx| {
                    if s.structure_popup
                        .as_ref()
                        .is_some_and(|m| m.popup.entity_id() == menu.entity_id())
                    {
                        s.structure_popup = None;
                        s.advance_structure_generation();
                        cx.notify();
                    }
                });
                s.structure_popup = Some(OpenMenu {
                    popup: popup.downgrade(),
                    targets: match &choices {
                        Choices::Pattern(_)
                        | Choices::Header(_)
                        | Choices::Spacer(_)
                        | Choices::Create(..) => vec![],
                        Choices::Arrange(actions) => actions.targets.clone(),
                        Choices::TrackClip { target, .. } => vec![target.clone()],
                        Choices::Object { targets, .. } => targets.clone(),
                    },
                    scope: menu_scope.clone(),
                    bounds: s.scroll.bounds(),
                    offset: s.scroll.offset(),
                    rem: window.rem_size(),
                    previous: window.focused(cx),
                    _dismiss: dismiss,
                });
                cx.notify();
            });
            let item = |label, op| {
                structure_item(label, op, timeline.clone(), menu_scope.clone(), generation)
            };
            let clipboard = |label, request, targets: &[String]| {
                clipboard_item(
                    label,
                    request,
                    targets.to_vec(),
                    timeline.clone(),
                    menu_scope.clone(),
                    generation,
                )
            };
            let processors = |menu: PopupMenu, target: &str| {
                let Some(dialog) = timeline.upgrade().and_then(|timeline| {
                    timeline.read(cx).object_processor_scope(target, window, cx)
                }) else {
                    return menu;
                };
                let timeline = timeline.clone();
                let guard = menu_scope.clone();
                menu.item(
                    popup::identified("Edit Note Processors", "score-object-note-processors")
                        .on_click(move |_, window, cx| {
                            let _ = timeline.update(cx, |timeline, cx| {
                                if timeline.structure_generation == generation
                                    && timeline.structure_current(&guard, window, cx)
                                {
                                    timeline.show_note_processors(dialog.clone(), window, cx);
                                }
                            });
                        }),
                )
            };
            let menu = crate::menus::popup_with_minimum(menu, window, 176.);
            let freeze = |menu: PopupMenu, targets: &[String]| {
                let Some(score) = timeline.upgrade() else {
                    return menu;
                };
                let Some(items) = targets
                    .iter()
                    .map(|target| {
                        score
                            .read(cx)
                            .freeze_mode(target, window, cx)
                            .map(|mode| (target.clone(), mode))
                    })
                    .collect::<Option<Vec<_>>>()
                else {
                    return menu;
                };
                let label = match items.as_slice() {
                    [] => return menu,
                    [(_, FreezeMode::Freeze)] => "Freeze SoundObject",
                    [(_, FreezeMode::Unfreeze)] => "Unfreeze SoundObject",
                    _ => "Freeze/Unfreeze ScoreObjects",
                };
                let request = FreezeRequest {
                    items,
                    scope: menu_scope.clone(),
                };
                let timeline = timeline.clone();
                menu.item(popup::identified(label, "score-freeze").on_click(
                    move |_, window, cx| {
                        let _ = timeline.update(cx, |score, cx| {
                            if score.structure_generation == generation
                                && score.structure_current(&request.scope, window, cx)
                            {
                                score.advance_structure_generation();
                                cx.emit(request.clone());
                            }
                        });
                    },
                ))
            };
            match choices {
                Choices::Pattern(target) => {
                    headers::Menu::new(timeline.clone(), menu_scope, generation)
                        .pattern(menu, target, cx)
                }
                Choices::Header(key) => {
                    headers::Menu::new(timeline.clone(), menu_scope, generation)
                        .row(menu, key, window, cx)
                }
                Choices::Spacer(owner) => {
                    headers::Menu::new(timeline.clone(), menu_scope, generation)
                        .spacer(menu, owner, window, cx)
                }
                Choices::Arrange(actions) => {
                    actions.items(menu, &timeline, &menu_scope, generation, window, cx)
                }
                Choices::TrackClip { target, transforms } => {
                    let menu = audio::clip_media_items(
                        menu,
                        timeline.clone(),
                        menu_scope.clone(),
                        generation,
                        target.clone(),
                        cx,
                    );
                    let menu = menu.item(clipboard("Copy", ScoreClipboardRequest::Copy, &[target]));
                    if let Some(actions) = transforms {
                        actions.items(menu, &timeline, &menu_scope, generation, window, cx)
                    } else {
                        menu
                    }
                }
                Choices::Create(options, paste, audio_target, selection) => {
                    let menu = menu.submenu("Add SoundObject", window, cx, {
                        let timeline = timeline.clone();
                        let scope = menu_scope.clone();
                        move |menu, window, _| {
                            let menu = crate::menus::bounded_popup(menu, window);
                            options.iter().fold(menu, |menu, (label, op)| {
                                menu.item(structure_item(
                                    label,
                                    op.clone(),
                                    timeline.clone(),
                                    scope.clone(),
                                    generation,
                                ))
                            })
                        }
                    });
                    let menu = match audio_target {
                        Some((target, start)) => audio::add_audio_item(
                            menu,
                            timeline.clone(),
                            menu_scope.clone(),
                            generation,
                            target,
                            start,
                        ),
                        None => menu,
                    };
                    let menu =
                        selection.items(menu, timeline.clone(), menu_scope.clone(), generation);
                    if paste.is_empty() {
                        menu
                    } else {
                        paste
                            .into_iter()
                            .fold(menu.separator(), |menu, (label, request)| {
                                menu.item(clipboard(label, request, &[]))
                            })
                    }
                }
                Choices::Object {
                    targets,
                    copyable,
                    removable,
                    transforms,
                } => {
                    let mut menu = menu;
                    if let [target] = targets.as_slice() {
                        if !target.starts_with("placement:") {
                            menu = menu
                                .item(item(
                                    "Duplicate",
                                    StructureEdit::Duplicate {
                                        target: target.clone(),
                                    },
                                ))
                                .separator();
                        }
                        if removable {
                            menu = menu.item(item(
                                "Remove",
                                StructureEdit::Delete {
                                    target: target.clone(),
                                },
                            ));
                        }
                        menu = processors(freeze(menu, &targets), target);
                        if let Some(score) = timeline.upgrade()
                            && let Some(path) = score.read(cx).frozen_source(target, cx)
                        {
                            let guard = menu_scope.clone();
                            let timeline = timeline.clone();
                            let target = target.clone();
                            menu = menu.item(
                                popup::identified("Refresh Waveform", "score-refresh-frozen")
                                    .on_click(move |_, window, cx| {
                                        let _ = timeline.update(cx, |score, cx| {
                                            if score.structure_generation == generation
                                                && score.structure_current(&guard, window, cx)
                                                && score.frozen_source(&target, cx).as_ref()
                                                    == Some(&path)
                                            {
                                                score.project.update(cx, |editor, cx| {
                                                    editor.reload_waveform(&path, cx)
                                                });
                                            }
                                        });
                                    }),
                            );
                        }
                    } else {
                        menu = freeze(menu, &targets);
                        if removable {
                            menu = menu.item(clipboard(
                                "Remove",
                                ScoreClipboardRequest::Delete,
                                &targets,
                            ));
                        }
                    }
                    if let Some(actions) = transforms {
                        menu = actions.items(menu, &timeline, &menu_scope, generation, window, cx);
                    }
                    if copyable {
                        menu = menu.separator().item(clipboard(
                            "Copy",
                            ScoreClipboardRequest::Copy,
                            &targets,
                        ));
                    }
                    if removable && copyable {
                        menu = menu.item(clipboard("Cut", ScoreClipboardRequest::Cut, &targets));
                    }
                    menu
                }
            }
        })
        .occlude(true)
        .into_any_element()
    }
}

fn library_drop_style(style: StyleRefinement, accepted: bool) -> StyleRefinement {
    if accepted {
        style.border_b_2().border_color(rgb(palette::PRIMARY))
    } else {
        style
    }
}

fn structure_item(
    label: &'static str,
    op: StructureEdit,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
) -> PopupMenuItem {
    popup::item(label).on_click(move |_, window, cx| {
        let _ = timeline.update(cx, |s, cx| {
            s.choose_structure(&scope, generation, op.clone(), window, cx);
        });
    })
}

fn clipboard_item(
    label: &'static str,
    request: ScoreClipboardRequest,
    targets: Vec<String>,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
) -> PopupMenuItem {
    let selector = match &request {
        ScoreClipboardRequest::PasteAsPolyObject { .. } => "score-paste-polyobject",
        ScoreClipboardRequest::PasteBsbAsMachine { .. } => "score-paste-bsb-as-machine",
        ScoreClipboardRequest::ReplaceWithBuffer { .. } => "score-replace-with-buffer",
        ScoreClipboardRequest::Copy => "score-copy",
        ScoreClipboardRequest::Paste { .. } | ScoreClipboardRequest::PasteAudioClip { .. } => {
            "score-paste"
        }
        _ => "",
    };
    let item = if selector.is_empty() {
        popup::item(label)
    } else {
        popup::identified(label, selector)
    };
    item.on_click(move |_, window, cx| {
        let _ = timeline.update(cx, |s, cx| {
            if s.structure_generation == generation && s.structure_current(&scope, window, cx) {
                s.advance_structure_generation();
                s.clipboard_command(request.clone(), targets.clone(), cx);
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use super::StructureEdit;
    use crate::{
        test_support::TARGETS,
        workbench::{PanelKey, timeline::tests::setup},
    };
    use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext};

    #[gpui::test]
    fn queued_menu_choice_cannot_follow_score_to_a_new_window(cx: &mut TestAppContext) {
        let (_dir, shell, project, mut main) = setup(cx, TARGETS);
        let (panel, timeline) = cx.read(|cx| {
            let owner = shell.read(cx);
            (
                owner
                    .pane_for(PanelKey::Score, cx)
                    .unwrap()
                    .entity_id()
                    .into(),
                owner.timeline.clone().unwrap(),
            )
        });
        let point = main.debug_bounds("timeline-block-0-0-0").unwrap().center();
        main.simulate_mouse_move(point, None, Modifiers::default());
        main.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
        main.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
        main.run_until_parked();
        let (generation, scope, target) = cx.read(|cx| {
            let t = timeline.read(cx);
            let menu = t.structure_popup.as_ref().unwrap();
            (
                t.structure_generation,
                menu.scope.clone(),
                menu.targets[0].clone(),
            )
        });
        main.update(|w, cx| shell.update(cx, |s, cx| s.float_panels(panel, false, w, cx)));
        main.run_until_parked();
        main.update(|w, cx| {
            timeline.update(cx, |t, cx| {
                assert!(t.structure_popup.is_none());
                assert!(!t.structure_current(&scope, w, cx));
                t.choose_structure(&scope, generation, StructureEdit::Delete { target }, w, cx);
            })
        });
        main.run_until_parked();
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
            scope.revision
        );
    }
}
