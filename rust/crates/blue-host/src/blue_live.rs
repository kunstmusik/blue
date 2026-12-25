//! Blue Live preparation and the script session that outlives one batch.
use super::{Options, java};
use blue_data::project::{
    BlueLiveBatch, BlueLiveOnLoad, BlueLiveRun, BlueLiveRuntimes, BlueLiveTrigger, HostReply,
    HostRequest, ProjectDocument,
};
use std::{
    hash::{BuildHasher, Hasher, RandomState},
    path::PathBuf,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

type Prepared = Result<BlueLiveBatch, String>;

/// Only the runtimes granted in `options` may run. A batch that needs another
/// is refused before any script starts, and cancellation discards the result.
/// Blocks while scripts run. This one-shot form keeps no script state.
pub fn prepare_blue_live_trigger(
    doc: &ProjectDocument,
    request: BlueLiveTrigger,
    options: &Options,
) -> Prepared {
    Scripts::default().prepare(doc, request, options)
}

/// What a script session was started for. A change of any of it retires it.
#[derive(Default, PartialEq)]
struct Identity {
    document: String,
    javascript: bool,
    external: bool,
    project_dir: Option<PathBuf>,
    java: Option<(PathBuf, PathBuf, Vec<blue_data::project::ClojureDependency>)>,
    on_load: Arc<[BlueLiveOnLoad]>,
}

/// The On Load scripts of one committed document.
struct Listed {
    document: String,
    revision: u32,
    on_load: Arc<[BlueLiveOnLoad]>,
}

/// What a worker keeps between batches.
#[derive(Default)]
struct Scripts {
    listed: Option<Listed>,
    #[cfg(test)]
    listings: usize,
    session: Session,
}

/// Interpreters shared by the batches of one input run. Both start lazily.
#[derive(Default)]
struct Session {
    identity: Identity,
    loaded: bool,
    #[cfg(feature = "javascript")]
    javascript: super::javascript::Session,
    java: java::Session,
}

impl Scripts {
    fn on_load(&mut self, doc: &ProjectDocument) -> Result<Arc<[BlueLiveOnLoad]>, String> {
        if let Some(listed) = &self.listed
            && listed.document == doc.document_id()
            && listed.revision == doc.revision()
        {
            return Ok(listed.on_load.clone());
        }
        #[cfg(test)]
        {
            self.listings += 1;
        }
        let on_load: Arc<[BlueLiveOnLoad]> =
            doc.blue_live_on_load().map_err(|e| e.to_string())?.into();
        self.listed = Some(Listed {
            document: doc.document_id().into(),
            revision: doc.revision(),
            on_load: on_load.clone(),
        });
        Ok(on_load)
    }

    fn prepare(
        &mut self,
        doc: &ProjectDocument,
        request: BlueLiveTrigger,
        options: &Options,
    ) -> Prepared {
        options.check()?;
        let runtimes = BlueLiveRuntimes {
            javascript: options.javascript && cfg!(feature = "javascript"),
            java: options.java.is_some(),
            external: options.external,
        };
        // A batch without scripts neither reads On Load nor touches the session.
        let on_load = if doc.blue_live_is_scripted(&request) {
            let on_load = self.on_load(doc)?;
            let identity = Identity {
                document: doc.document_id().into(),
                javascript: runtimes.javascript,
                external: runtimes.external,
                project_dir: options.project_dir.clone(),
                java: options.java.as_ref().map(|java| {
                    (
                        java.jar.clone(),
                        java.project_dir.clone(),
                        java.clojure_dependencies.clone(),
                    )
                }),
                on_load: on_load.clone(),
            };
            if self.session.identity != identity {
                self.session = Session {
                    identity,
                    ..Session::default()
                };
            }
            Some(on_load)
        } else {
            None
        };
        self.session.run(doc, request, runtimes, on_load, options)
    }
}

impl Session {
    fn run(
        &mut self,
        doc: &ProjectDocument,
        request: BlueLiveTrigger,
        runtimes: BlueLiveRuntimes,
        on_load_scripts: Option<Arc<[BlueLiveOnLoad]>>,
        options: &Options,
    ) -> Prepared {
        #[cfg(feature = "javascript")]
        self.javascript.start_batch();
        let count = on_load_scripts.as_ref().map_or(0, |list| list.len());
        let run = BlueLiveRun {
            runtimes,
            // Fresh for every batch, as Math.random is in Electron.
            seed: Some(RandomState::new().build_hasher().finish()),
            on_load: !self.loaded,
            on_load_scripts,
            cancelled: options.cancelled.clone(),
        };
        let mut loads = 0;
        let mut broken = false;
        let result = doc.prepare_blue_live_trigger_with_host(request, &run, &mut |request| {
            options.check()?;
            let on_load =
                matches!(&request, HostRequest::Script { phase, .. } if phase == "onLoad");
            let reply = self.resolve(doc, request, options);
            match &reply {
                Ok(_) => loads += usize::from(on_load),
                // A partly run On Load, an interrupted script and a dead
                // helper each leave state nobody can rely on.
                Err(_) => {
                    broken |= on_load
                        || options.cancelled.load(Ordering::Acquire)
                        || self.interpreters_broken()
                }
            }
            reply
        });
        self.loaded |= loads > 0 && loads == count;
        // Cancellation between two On Load scripts also leaves it half done.
        broken |= !self.loaded && loads > 0;
        broken |= self.interpreters_broken();
        if broken {
            *self = Self::default();
        }
        options.check()?;
        result.map_err(|e| e.to_string())
    }

    fn interpreters_broken(&self) -> bool {
        #[cfg(feature = "javascript")]
        if self.javascript.broken() {
            return true;
        }
        self.java.broken()
    }

    fn resolve(
        &mut self,
        doc: &ProjectDocument,
        request: HostRequest,
        options: &Options,
    ) -> Result<HostReply, String> {
        match request {
            #[cfg(feature = "javascript")]
            request if matches!(&request, HostRequest::Script { language, .. } if language == "javascript") => {
                self.javascript.resolve(request, options)
            }
            HostRequest::Script {
                language,
                code,
                command,
                ..
            } if language == "external" => {
                super::external::resolve(command.as_deref().unwrap_or(""), &code, options)
            }
            // Blue Live never reads audio files.
            HostRequest::Audio { .. } => Err("Blue Live cannot read audio files.".into()),
            request => self
                .java
                .resolve(doc, request, options.java.as_ref(), &options.cancelled),
        }
    }
}

struct Command {
    document: Arc<ProjectDocument>,
    request: BlueLiveTrigger,
    options: Options,
    reply: SyncSender<Prepared>,
}

/// A thread owning one input run's script session. Batches run in order.
/// Dropping it ends the session once the running batch returns, so cancel
/// that batch first.
pub struct BlueLiveWorker {
    commands: SyncSender<Command>,
}

impl BlueLiveWorker {
    pub fn start() -> Result<Self, String> {
        let (commands, queue) = mpsc::sync_channel::<Command>(1);
        thread::Builder::new()
            .name("blue-live-preparation".into())
            .spawn(move || {
                let mut scripts = Scripts::default();
                for command in queue {
                    let result =
                        scripts.prepare(&command.document, command.request, &command.options);
                    let _ = command.reply.send(result);
                }
            })
            .map_err(|error| format!("Cannot start the Blue Live worker: {error}"))?;
        Ok(Self { commands })
    }

    /// Queue one batch without blocking. Its options carry its cancellation.
    pub fn submit(
        &self,
        document: Arc<ProjectDocument>,
        request: BlueLiveTrigger,
        options: Options,
    ) -> Result<Receiver<Prepared>, String> {
        let (reply, response) = mpsc::sync_channel(1);
        self.commands
            .try_send(Command {
                document,
                request,
                options,
                reply,
            })
            .map_err(|_| "The Blue Live worker cannot accept a batch.".to_string())?;
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_load_is_listed_only_for_scripted_batches_and_once_per_revision() {
        let cell =
            |id: &str, sound: &str| format!(r#"<liveObject uniqueId="{id}">{sound}</liveObject>"#);
        let xml = include_str!("../../../fixtures/scheduled-piano-roll.blue").replace(
            "</blueData>",
            &format!(
                r#"<liveData><liveObjectBins columns="1" rows="2"><bin>{}{}</bin></liveObjectBins></liveData></blueData>"#,
                cell(
                    "plain",
                    r#"<soundObject type="blue.soundObject.GenericScore"><score>i1 0 1</score></soundObject>"#
                ),
                cell(
                    "script",
                    r#"<soundObject type="blue.soundObject.JavaScriptObject"><javaScriptCode>score = '';</javaScriptCode></soundObject>"#
                ),
            ),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "live.blue", "live").ok);
        let mut scripts = Scripts::default();
        let options = Options {
            javascript: true,
            ..Options::default()
        };
        let mut run = |id: &str| {
            let request = BlueLiveTrigger::Selected(id.into());
            scripts.prepare(&doc, request, &options).unwrap();
            scripts.listings
        };
        assert_eq!(run("plain"), 0);
        assert_eq!(run("script"), usize::from(cfg!(feature = "javascript")));
        assert_eq!(run("script"), 1);
    }

    #[test]
    fn identity_differs_when_clojure_dependencies_change() {
        let dep = |c: &str, v: &str| blue_data::project::ClojureDependency {
            coordinates: c.into(),
            version: v.into(),
        };
        let jar = PathBuf::from("helper.jar");
        let dir = PathBuf::from("proj");
        let a = Identity {
            document: "doc".into(),
            javascript: false,
            external: false,
            project_dir: None,
            java: Some((
                jar.clone(),
                dir.clone(),
                vec![dep("org.clojure/data.json", "2.5.1")],
            )),
            on_load: Arc::from([]),
        };
        let b = Identity {
            document: "doc".into(),
            javascript: false,
            external: false,
            project_dir: None,
            java: Some((
                jar.clone(),
                dir.clone(),
                vec![dep("org.clojure/data.json", "2.5.0")],
            )),
            on_load: Arc::from([]),
        };
        let empty = Identity {
            document: "doc".into(),
            javascript: false,
            external: false,
            project_dir: None,
            java: Some((jar, dir, vec![])),
            on_load: Arc::from([]),
        };
        assert!(a != b);
        assert!(a != empty);
        assert!(b != empty);
    }
}
