//! The scale row activates the workbench's reset or native file chooser.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScaleControl {
    Load,
    Reset,
}

pub(crate) struct PianoScaleRequest {
    control: ScaleControl,
    binding: Rc<PianoRollBinding>,
    generation: u64,
    property_generation: u64,
    prompt_epoch: Option<u64>,
}

impl PianoScaleRequest {
    pub(crate) fn reset(&self) -> bool {
        self.control == ScaleControl::Reset
    }
}

pub(crate) struct PianoScaleCompletion {
    binding: Rc<PianoRollBinding>,
    generation: u64,
    property_generation: u64,
}

impl PianoScaleCompletion {
    pub(crate) fn binding(&self) -> &PianoRollBinding {
        &self.binding
    }
}

pub(in crate::workbench::piano_roll) struct ScalePress {
    control: ScaleControl,
    frame: GridFrame,
    scroll: Point<Pixels>,
    rem: Pixels,
    _activation: Subscription,
}

impl EventEmitter<PianoScaleRequest> for PianoRollEditor {}

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll) fn invalidate_scale(&mut self) -> bool {
        self.scale_generation += 1;
        self.scale_press.take().is_some()
    }

    pub(super) fn press_scale(
        &mut self,
        control: ScaleControl,
        generation: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        self.scale_press = None;
        if !self.scale_control_is_current(generation, window, cx) {
            return;
        }
        let Some(frame) = self.frame(window, cx) else {
            return;
        };
        self.scale_press = Some(ScalePress {
            control,
            frame,
            scroll: self.property_scroll.offset(),
            rem: window.rem_size(),
            _activation: cx.observe_window_activation(window, |editor, window, _| {
                if !window.is_window_active() {
                    editor.scale_press = None;
                }
            }),
        });
    }

    pub(super) fn activate_scale(
        &mut self,
        control: ScaleControl,
        generation: (u64, u64),
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.scale_control_is_current(generation, window, cx) {
            return;
        }
        if let ClickEvent::Mouse(event) = event {
            let button = match control {
                ScaleControl::Load => MouseButton::Left,
                ScaleControl::Reset => MouseButton::Right,
            };
            if event.down.button != button || event.up.button != button {
                return;
            }
            let Some(press) = self.scale_press.take() else {
                return;
            };
            if press.control != control
                || press.scroll != self.property_scroll.offset()
                || press.rem != window.rem_size()
                || self.frame(window, cx).as_ref() != Some(&press.frame)
            {
                return;
            }
        }
        let Some(binding) = self.editable_scale_binding(cx).cloned() else {
            return;
        };
        self.invalidate_scale();
        cx.emit(PianoScaleRequest {
            control,
            binding,
            generation: self.scale_generation,
            property_generation: self.property_generation,
            prompt_epoch: self.prompt_epoch,
        });
        cx.notify();
        cx.stop_propagation();
    }

    fn scale_control_is_current(&self, generation: (u64, u64), window: &Window, cx: &App) -> bool {
        generation == (self.scale_generation, self.property_generation)
            && window.is_window_active()
            && window.rem_size() == cx.theme().font_size
            && self.editable_scale_binding(cx).is_some()
    }

    fn editable_scale_binding(&self, cx: &App) -> Option<&Rc<PianoRollBinding>> {
        let draft = self.properties.as_ref()?;
        (self.tab == RollTab::Properties
            && self.dock.geometry(cx).is_some()
            && self.properties_editable(&draft.binding, cx))
        .then_some(&draft.binding)
    }

    pub(crate) fn scale_request_is_current(&self, request: &PianoScaleRequest, cx: &App) -> bool {
        self.scale_generation == request.generation
            && self.property_generation == request.property_generation
            && self.prompt_epoch == request.prompt_epoch
            && self
                .editable_scale_binding(cx)
                .is_some_and(|binding| Rc::ptr_eq(binding, &request.binding))
    }

    /// Workbench calls this synchronously after validating the request and
    /// settling the text draft, which can advance the revision of this roll.
    pub(crate) fn scale_completion(
        &self,
        request: &PianoScaleRequest,
        cx: &App,
    ) -> Option<PianoScaleCompletion> {
        let binding = self.editable_scale_binding(cx)?;
        (same_target(binding, &request.binding)
            && self.prompt_epoch == request.prompt_epoch
            && !self.has_property_draft(cx))
        .then(|| PianoScaleCompletion {
            binding: binding.clone(),
            generation: self.scale_generation,
            property_generation: self.property_generation,
        })
    }

    pub(crate) fn scale_completion_is_current(
        &self,
        completion: &PianoScaleCompletion,
        cx: &App,
    ) -> bool {
        self.scale_generation == completion.generation
            && self.property_generation == completion.property_generation
            && !self.has_property_draft(cx)
            && self
                .editable_scale_binding(cx)
                .is_some_and(|binding| Rc::ptr_eq(binding, &completion.binding))
    }
}
