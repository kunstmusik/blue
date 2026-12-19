use super::{BsbEdit, BsbKind, Entry, EntryKind, Hit, INVALID_NUMBER, Rect, hit, stored_path};
use blue_data::project::{BsbBindingLock, ProjectDocument};
use gpui_kit::{self as gpui, TestAppContext};
use std::path::Path;

const SIGNAL: &str =
    include_str!("../../../../../../rust/crates/blue-data/tests/bsb-controls.blue");

fn at(rect: Rect) -> (f32, f32) {
    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
}

#[gpui::test]
fn entries_use_measured_regions_and_leave_passive_or_locked_controls_alone(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(SIGNAL, "bsb-fields.blue", "field-fixture").ok);
        let id = doc.instrument_targets().remove(0).id;
        let interface = doc.bsb_interface(&id).unwrap();
        let layout = super::super::Layout::new(&interface, cx);
        let by_name = |name| {
            layout
                .items
                .iter()
                .find(|item| item.widget.name == name)
                .unwrap()
        };

        let text = by_name("desc");
        let Some(Hit::Entry(entry)) = hit(text, at(text.body), 1) else {
            panic!("expected a text entry");
        };
        assert_eq!(entry.rect, text.body);

        let file = by_name("sample");
        assert!(matches!(hit(file, at(file.body), 1), Some(Hit::Entry(_))));
        assert!(matches!(
            hit(file, at(file.value.unwrap()), 1),
            Some(Hit::Browse)
        ));

        let knob = by_name("gain");
        assert!(hit(knob, at(knob.value.unwrap()), 2).is_none());

        let mut bank = by_name("partials").clone();
        let rect = bank.sliders[1].value.unwrap();
        let point = at(rect);
        assert!(hit(&bank, point, 1).is_none());
        assert!(hit(&bank, at(bank.sliders[1].body), 2).is_none());
        let Some(Hit::Entry(entry)) = hit(&bank, point, 2) else {
            panic!("expected a bank entry");
        };
        assert_eq!(entry.rect, rect.clipped_to(bank.body));
        assert!(hit(&bank, (bank.body.x + bank.body.w, point.1), 2).is_none());
        assert!(matches!(
            entry.edit(" -0.5 ").unwrap(),
            Some(BsbEdit::SetSlider {
                index: 1,
                value: 0.,
                ..
            })
        ));
        assert!(entry.edit(&entry.original).unwrap().is_none());
        assert!(matches!(
            entry.edit("0.48").unwrap(),
            Some(BsbEdit::SetSlider {
                index: 1,
                value: 0.5,
                ..
            })
        ));
        assert_eq!(entry.edit("0.1 extra").unwrap_err(), INVALID_NUMBER);
        assert_eq!(entry.edit("1e999").unwrap_err(), INVALID_NUMBER);

        let BsbKind::SliderBank { sliders, .. } = &mut bank.widget.kind else {
            unreachable!();
        };
        sliders[1].binding.lock = Some(BsbBindingLock::Automated);
        assert!(hit(&bank, point, 2).is_none());
    });
}

#[test]
fn accepted_text_preserves_tabs_and_line_breaks() {
    let entry = Entry {
        rect: Rect::default(),
        widget: "test-text-field".into(),
        original: "a\tb\nc".into(),
        kind: EntryKind::Text,
    };
    assert!(entry.edit("a\tb\nc").unwrap().is_none());
    assert!(matches!(
        entry.edit("a\tb\nchanged ").unwrap(),
        Some(BsbEdit::SetText { widget, value })
            if widget == "test-text-field" && value == "a\tb\nchanged "
    ));
}

#[test]
fn selected_paths_keep_project_relative_names_and_external_paths() {
    let root = if cfg!(windows) {
        Path::new("C:\\")
    } else {
        Path::new("/")
    };
    let project = root.join("project").join("test.blue");
    let inside = root.join("project").join("media").join("tone.wav");
    assert_eq!(
        stored_path(&inside, Some(&project)).unwrap(),
        "media/tone.wav"
    );

    let outside = root.join("project-sibling").join("tone.wav");
    let stored = stored_path(&outside, Some(&project)).unwrap();
    assert!(Path::new(&stored).is_absolute());
    assert_eq!(Path::new(&stored).file_name(), outside.file_name());
    assert!(stored_path(Path::new("relative"), Some(&project)).is_err());

    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let inside = root.join("project").join("a\\b.wav");
        assert!(
            stored_path(&inside, Some(&project))
                .unwrap_err()
                .contains("backslash")
        );
        let non_unicode = root.join(OsStr::from_bytes(b"\xff"));
        assert!(stored_path(&non_unicode, Some(&project)).is_err());
    }
}
