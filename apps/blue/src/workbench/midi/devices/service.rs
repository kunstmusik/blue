//! A source belongs to the application. The last activated project supplies
//! its destination, even while a dialog or another application has focus.
//! Only committed choices may start workers. A retry or rapid re-enable
//! waits for the previous native connection to finish closing.
use super::{Route, Session, State};
use crate::{
    engine::Player,
    project::ProjectEditor,
    settings::{self, MidiPreferenceKey},
};
use gpui_kit::{
    App, AppContext, Context, Entity, EntityId, Global, Subscription, Task, WeakEntity,
};
use std::{collections::BTreeMap, sync::Arc, thread::JoinHandle, time::Duration};

#[cfg(test)]
mod tests;

struct MidiService(Entity<Service>);
impl Global for MidiService {}

fn service(cx: &App) -> Option<Entity<Service>> {
    cx.try_global::<MidiService>().map(|s| s.0.clone())
}

pub(crate) fn install_midi(cx: &mut App) {
    if service(cx).is_some() {
        return;
    }
    let entity = cx.new(|cx| {
        let mut service = Service {
            settings: Some(settings::observe_midi(cx, Service::apply)),
            _quit: cx.on_app_quit(|this, cx| {
                this.settings = None;
                this.poll = None;
                this.owner = None;
                this.route = None;
                for (key, source) in std::mem::take(&mut this.sources) {
                    this.close(key, source);
                }
                let workers = std::mem::take(&mut this.closing);
                cx.background_executor().spawn(async move {
                    for worker in workers.into_values() {
                        let _ = worker.join();
                    }
                })
            }),
            owner: None,
            route: None,
            sources: Default::default(),
            closing: Default::default(),
            poll: None,
            pulse: 0,
        };
        service.apply(cx);
        service
    });
    cx.set_global(MidiService(entity));
}

pub(crate) fn observe_midi_service<T: 'static>(
    cx: &mut Context<T>,
    mut callback: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    let Some(service) = service(cx) else {
        return Subscription::new(|| {});
    };
    cx.observe(&service, move |this, _, cx| callback(this, cx))
}

pub(crate) fn midi_state(key: &MidiPreferenceKey, cx: &App) -> Option<State> {
    Some(service(cx)?.read(cx).sources.get(key)?.state.clone())
}

pub(crate) fn midi_activity(cx: &App) -> bool {
    service(cx).is_some_and(|service| service.read(cx).pulse > 0)
}

pub(crate) fn retry_midi(key: MidiPreferenceKey, cx: &mut App) {
    if let Some(service) = service(cx) {
        service.update(cx, |service, cx| {
            service.apply(cx);
            if let Some(source) = service.sources.get_mut(&key)
                && matches!(source.state, State::Ended(_))
            {
                source.state = State::Connecting;
                service.start_pending(cx);
                cx.notify();
            }
        });
    }
}

pub(in crate::workbench) fn activate(
    id: EntityId,
    project: &Entity<ProjectEditor>,
    player: &Entity<Player>,
    cx: &mut App,
) {
    if let Some(service) = service(cx) {
        service.update(cx, |service, cx| {
            if service.owner.as_ref().is_none_or(|owner| owner.id != id) {
                service.replace_route(None);
                service.owner = Some(Owner {
                    id,
                    verified_revision: None,
                    project: project.downgrade(),
                    player: player.downgrade(),
                    _project: cx.observe(project, |service, _, cx| service.refresh_route(cx)),
                    _player: cx.observe(player, |service, _, cx| service.refresh_route(cx)),
                });
            }
            service.refresh_route(cx);
        });
    }
}

pub(in crate::workbench) fn retire(id: EntityId, cx: &mut App) {
    deselect(Some(id), cx);
}

// A standalone editor is an explicit switch away from project input.
// Window teardown is conditional, so a late close cannot clear a new owner.
pub(in crate::workbench) fn deselect(id: Option<EntityId>, cx: &mut App) {
    if let Some(service) = service(cx) {
        service.update(cx, |service, _| {
            if service
                .owner
                .as_ref()
                .is_some_and(|owner| id.is_none_or(|id| owner.id == id))
            {
                service.owner = None;
                service.replace_route(None);
            }
        });
    }
}

struct Owner {
    id: EntityId,
    verified_revision: Option<u32>,
    project: WeakEntity<ProjectEditor>,
    player: WeakEntity<Player>,
    _project: Subscription,
    _player: Subscription,
}

impl Owner {
    fn route(&mut self, current: Option<&Arc<Route>>, cx: &App) -> Option<Arc<Route>> {
        let project = self.project.upgrade()?;
        let editor = project.read(cx);
        let doc = editor.history()?.document();
        let port = self.player.upgrade()?.read(cx).input_port(doc)?;
        // Compatible live edits preserve installed instruments, mapping
        // and lease. Share one immutable snapshot across all sources.
        if let Some(route) = current
            && route.document.document_id() == doc.document_id()
            && route.port.same_run(&port)
            && (self.verified_revision == Some(doc.revision())
                || doc
                    .midi_input()
                    .is_ok_and(|mapping| mapping == route.mapping))
        {
            self.verified_revision = Some(doc.revision());
            return Some(route.clone());
        }
        self.verified_revision = Some(doc.revision());
        Some(Arc::new(Route {
            document: doc.clone(),
            mapping: doc.midi_input().ok()?,
            port,
            routing: editor.midi_routing.clone(),
        }))
    }
}

struct Source {
    name: String,
    state: State,
    session: Option<Session>,
}

struct Service {
    settings: Option<Subscription>,
    _quit: Subscription,
    owner: Option<Owner>,
    route: Option<Arc<Route>>,
    sources: BTreeMap<MidiPreferenceKey, Source>,
    closing: BTreeMap<MidiPreferenceKey, JoinHandle<()>>,
    poll: Option<Task<()>>,
    pulse: u8,
}

impl Service {
    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.settings.is_none() {
            return;
        }
        let preferences = settings::midi_preferences(cx);
        let mut previous = std::mem::take(&mut self.sources);
        let mut changed = false;
        for (key, name) in preferences.enabled() {
            let source = if previous.get(key).is_some_and(|source| source.name == name) {
                previous.remove(key).unwrap()
            } else {
                changed = true;
                Source {
                    name: name.to_owned(),
                    state: State::Connecting,
                    session: None,
                }
            };
            self.sources.insert(key.clone(), source);
        }
        for (key, source) in previous {
            self.close(key, source);
            changed = true;
        }
        if changed {
            self.start_pending(cx);
            cx.notify();
        }
    }

    fn close(&mut self, key: MidiPreferenceKey, source: Source) {
        if let Some(session) = source.session {
            self.closing.insert(key, session.stop());
        }
    }

    fn start_pending(&mut self, cx: &mut Context<Self>) {
        self.refresh_route(cx);
        let mut workers = self.closing.len()
            + self
                .sources
                .values()
                .filter(|s| s.session.is_some())
                .count();
        for (key, source) in &mut self.sources {
            if workers >= settings::MidiPreferences::MAX_ENABLED {
                break;
            }
            if source.state != State::Connecting
                || source.session.is_some()
                || self.closing.contains_key(key)
            {
                continue;
            }
            match Session::start(key.clone(), source.name.clone(), self.route.clone()) {
                Ok(session) => {
                    source.session = Some(session);
                    workers += 1;
                }
                Err(error) => {
                    source.state = State::Ended(error);
                    cx.notify();
                }
            }
        }
        if self.poll.is_none() && (!self.sources.is_empty() || !self.closing.is_empty()) {
            let timer = cx.background_executor().clone();
            self.poll = Some(cx.spawn(async move |service, cx| {
                loop {
                    timer.timer(Duration::from_millis(20)).await;
                    if !matches!(service.update(cx, Self::tick), Ok(true)) {
                        break;
                    }
                }
            }));
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.closing.len();
        self.closing.retain(|_, worker| !worker.is_finished());
        if before != self.closing.len() {
            self.start_pending(cx);
        }
        // The engine consumes panic and advances its lease off-thread.
        // No UI notification is required to resume accepting fresh notes.
        self.refresh_route(cx);
        let active = self.pulse > 0;
        self.pulse = self.pulse.saturating_sub(1);
        let mut changed = false;
        for (key, source) in &mut self.sources {
            let Some(session) = &source.session else {
                continue;
            };
            let (state, activity) = session.poll();
            if activity {
                self.pulse = 6;
            }
            if source.state != state {
                if matches!(state, State::Ended(_))
                    && let Some(session) = source.session.take()
                {
                    self.closing.insert(key.clone(), session.stop());
                }
                source.state = state;
                changed = true;
            }
        }
        if changed || active != (self.pulse > 0) {
            cx.notify();
        }
        if self.closing.is_empty()
            && self.pulse == 0
            && self.sources.values().all(|source| source.session.is_none())
        {
            self.poll = None;
            return false;
        }
        true
    }

    fn refresh_route(&mut self, cx: &App) {
        let next = self
            .owner
            .as_mut()
            .filter(|_| {
                self.sources
                    .values()
                    .any(|s| !matches!(s.state, State::Ended(_)))
            })
            .and_then(|owner| owner.route(self.route.as_ref(), cx));
        if !matches!((&self.route, &next), (Some(old), Some(new)) if Arc::ptr_eq(old, new))
            && (self.route.is_some() || next.is_some())
        {
            self.replace_route(next);
        }
    }

    fn replace_route(&mut self, route: Option<Arc<Route>>) {
        for session in self.sources.values().filter_map(|s| s.session.as_ref()) {
            session.replace_route(route.clone());
        }
        self.route = route;
    }
}
