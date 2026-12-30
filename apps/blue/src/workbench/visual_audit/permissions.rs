//! Compare real consent dialogs and display-only permission rows. No action
//! is authorized, no runtime starts and no dependency resolution is requested.
use super::*;
use crate::script_permission::{self, store::PermissionKind};
use gpui_kit::{
    base::test_support::{find, snapshots},
    component::WindowExt,
};

pub(super) fn install(home: &Path, cx: &mut App) {
    crate::settings::install_at(home.join("settings.json"), cx);
    cx.set_global(script_permission::TestRuntime(Ok(home.join("absent.jar"))));
    assert_eq!(crate::settings::folder(cx).as_deref(), Some(home));
}

#[derive(Clone, Copy)]
pub(super) enum Case {
    JavaScript,
    External,
    Clojure,
    Scripts,
    Properties,
}

impl Case {
    pub(super) const ALL: [Self; 5] = [
        Self::JavaScript,
        Self::External,
        Self::Clojure,
        Self::Scripts,
        Self::Properties,
    ];

    pub(super) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::JavaScript => ("JavaScript", "permission-prompt"),
            Self::External => ("External", "permission-prompt"),
            Self::Clojure => ("Clojure", "permission-prompt"),
            Self::Scripts => ("Scripts", "settings-display-rows"),
            Self::Properties => ("Properties", "project-properties-display-rows"),
        }
    }

    pub(super) fn open(
        self,
        app: &mut VisualTestAppContext,
        viewport: Size<Pixels>,
        fixture: &Path,
    ) -> io::Result<(AnyWindowHandle, Option<AnyWindowHandle>)> {
        if matches!(self, Self::Scripts) {
            let rows = [
                PermissionKind::JavaScript,
                PermissionKind::External,
                PermissionKind::Java,
                PermissionKind::ClojureLibraries,
            ]
            .into_iter()
            .map(|kind| script_permission::store::Entry {
                kind,
                path: fixture.with_file_name("Study.blue"),
                fingerprint: String::new(),
            })
            .collect();
            let handle = app
                .open_offscreen_window(viewport, |window, cx| {
                    let view = crate::settings::audit_scripts(rows, window, cx);
                    let content = document_content(view, cx);
                    cx.new(|cx| gpui::component::Root::new(content, window, cx))
                })
                .map_err(io::Error::other)?;
            app.run_until_parked();
            return Ok((handle.into(), None));
        }

        let path = fixture.with_file_name("Study.blue");
        let (kind, fields) = match self {
            Self::JavaScript => (
                "JavaScriptObject",
                "<javaScriptCode>score = ''</javaScriptCode>",
            ),
            Self::External => (
                "External",
                "<commandLine>example-score $infile</commandLine><text>Example</text>",
            ),
            Self::Clojure => ("ClojureObject", r#"<clojureCode>""</clojureCode>"#),
            Self::Properties => ("GenericScore", "<score>i1 0 2 440 0.2</score>"),
            Self::Scripts => unreachable!(),
        };
        let mut xml = SINE
            .replace("GenericScore", kind)
            .replace("<score>i1 0 2 440 0.2</score>", fields);
        if matches!(self, Self::Clojure) {
            xml = xml.replace("</blueData>", r#"<pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData"><clojureLibraryEntry><coordinates>org.clojure/data.json</coordinates><version>2.5.1</version></clojureLibraryEntry></blueDataObject></pluginData></blueData>"#);
        }
        if matches!(self, Self::Properties) {
            assert_eq!(xml, SINE);
        }
        fs::write(&path, xml)?;
        let (main, shell) = mount(app, viewport, ProjectEditor::open(path, true).into())?;
        let project = app.read(|cx| {
            let super::super::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected audit project")
            };
            assert!(project.read(cx).history().is_some());
            project.clone()
        });
        if matches!(self, Self::Properties) {
            // Give the Information page the entire viewport to show all rows.
            let handle = mount_properties(app, viewport, project, &shell, |page| {
                page.audit_permission_rows();
            })?;
            app.update_window(handle, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                for id in [
                    "scripts-withdraw-javascript",
                    "scripts-withdraw-java",
                    "scripts-withdraw-external",
                    "scripts-withdraw-clojure-libraries",
                ] {
                    let action = find(window, &[], &id.into()).expect("permission row");
                    assert!(action.visible());
                    assert!(
                        action
                            .label()
                            .is_some_and(|name| name.starts_with("Withdraw "))
                    );
                }
            })
            .map_err(io::Error::other)?;
            return Ok((handle, Some(main)));
        }

        app.update_window(main, |_, window, cx| {
            let doc = project.read(cx).document().unwrap();
            let needs = script_permission::play_needs(doc);
            match self {
                Self::JavaScript => assert!(needs.javascript.is_some()),
                Self::External => {
                    assert!(needs.external.is_some() && doc.external_commands().len() == 1)
                }
                Self::Clojure => {
                    assert!(needs.clojure.is_some() && doc.clojure_dependencies().len() == 1)
                }
                _ => unreachable!(),
            }
            assert!(!script_permission::permit(
                &project,
                |_| needs,
                window,
                cx,
                |_, _| panic!("audit must never approve")
            ));
            assert!(window.has_active_dialog(cx));
            window.refresh();
        })
        .map_err(io::Error::other)?;
        app.run_until_parked();
        app.update_window(main, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            let title = if matches!(self, Self::Clojure) {
                "Allow Scripts and Clojure Libraries in This Project?"
            } else {
                "Allow Scripts in This Project?"
            };
            assert!(snapshots(window).iter().any(|entry| entry.role() == Some(Role::Dialog)
                && entry.label() == Some(title)));
            for id in ["scripts-deny", "scripts-once", "scripts-always"] {
                let action = find(window, &[], &id.into()).expect("permission choice");
                assert!(action.visible());
                assert_eq!(action.focused(), Some(id == "scripts-deny"));
            }
        })
        .map_err(io::Error::other)?;
        app.read(|cx| assert!(project.read(cx).script_prompt_open()));
        Ok((main, None))
    }
}
