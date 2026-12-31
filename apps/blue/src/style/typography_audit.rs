//! Guard the GPUI Styled and text shaping entry points, including calls split across lines.
//! This is a conservative source check, not a Rust parser. Keep examples of
//! forbidden spellings in this test module rather than production comments.

use std::{fs, path::Path};

// Each owner gets one occurrence of the exact reviewed expression.
const REVIEWED: &[(&str, &str)] = &[
    ("style/typography.rs", "text_size(unit(role.size()))"),
    // The chooser renders a sample using the composer's draft BSB font.
    (
        "workbench/bsb/designer/fonts/form.rs",
        "text_size(unit(preview_size))",
    ),
    // For drawn labels pin both arguments through the comma after the size.
    (
        "workbench/sound_object_editor/lines/graph.rs",
        "shape_line(text.into(),unit(TextRole::Subheadline.size()).to_pixels(plot.rem),",
    ),
    (
        "workbench/sound_object_editor/sequencers/jmask/graph.rs",
        "shape_line(text.into(),unit(TextRole::Subheadline.size()).to_pixels(plot.rem),",
    ),
    (
        "workbench/timeline/curves/readout.rs",
        "shape_line(text.into(),unit(TextRole::Subheadline.size()).to_pixels(rem),",
    ),
    (
        "workbench/mixer/meters/view.rs",
        "shape_line(label.label.into(),px(METER_FONT_SIZE*rem_scale),",
    ),
    // Project-authored BSB font scaled to the canvas.
    (
        "workbench/bsb/paint.rs",
        "shape_line(label.into(),px(font_px*self.scale),",
    ),
];

fn unreviewed(path: &Path, source: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut reviewed = REVIEWED
        .iter()
        .find_map(|&(owner, call)| (path == Path::new(owner)).then_some(call));
    for (index, _) in source
        .match_indices("text_")
        .chain(source.match_indices("shape_line"))
    {
        let before = source[..index].trim_end();
        if !before.ends_with('.') && !before.ends_with("::") {
            continue; // Includes the unrelated BSB text_size measurement function.
        }
        let rest = &source[index..];
        let method = rest
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap();
        if !matches!(
            method,
            "text_size"
                | "text_xs"
                | "text_sm"
                | "text_base"
                | "text_lg"
                | "text_xl"
                | "text_2xl"
                | "text_3xl"
                | "shape_line"
        ) {
            continue;
        }
        // Ignore wrapping and indentation, but require the whole reviewed size.
        if reviewed.is_some_and(|call| {
            rest.chars()
                .filter(|c| !c.is_whitespace())
                .take(call.len())
                .eq(call.chars())
        }) {
            reviewed = None;
            continue;
        }
        let line = source[..index].bytes().filter(|&b| b == b'\n').count() + 1;
        errors.push(format!("{}:{line}: {method}", path.display()));
    }
    errors
}

#[test]
fn application_text_uses_desktop_roles() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending = vec![root.clone()];
    let mut errors = Vec::new();
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path.strip_prefix(&root).unwrap();
            if path.extension().is_some_and(|ext| ext == "rs")
                && relative != Path::new("style/typography_audit.rs")
            {
                errors.extend(unreviewed(relative, &fs::read_to_string(&path).unwrap()));
            }
        }
    }
    errors.sort();
    assert!(
        errors.is_empty(),
        "Use a desktop type role (docs/typography.md):\n{}",
        errors.join("\n")
    );
}

#[test]
fn catches_raw_sizes_across_lines_and_qualified_calls() {
    let source = "div().text_color(color).\n text_size (\n unit(10.)\n ).text_xs().text_sm()\nStyled::text_size(el, size)";
    assert_eq!(
        unreviewed(Path::new("view.rs"), source),
        [
            "view.rs:2: text_size",
            "view.rs:4: text_xs",
            "view.rs:4: text_sm",
            "view.rs:5: text_size",
        ]
    );
    assert!(
        unreviewed(
            Path::new("view.rs"),
            "text_size(&runs); div().text_center().text_ellipsis()"
        )
        .is_empty()
    );
}

#[test]
fn reviewed_sizes_are_limited_to_one_exact_call_per_owner() {
    for &(owner, call) in REVIEWED {
        let source = format!("el.{call}");
        let path = Path::new(owner);
        assert!(unreviewed(path, &source).is_empty());
        assert_eq!(unreviewed(Path::new("other.rs"), &source).len(), 1);
        let extra = format!("{source}; {source}; div().text_size(unit(9.))");
        assert_eq!(unreviewed(path, &extra).len(), 2);
    }
}

#[test]
fn drawn_labels_require_the_reviewed_pixel_size() {
    let path = Path::new("workbench/sound_object_editor/lines/graph.rs");
    let source = "window.text_system().shape_line(
        text.into(),
        unit(TextRole::Subheadline.size()).to_pixels(plot.rem),
        &[run], None,
    )";
    assert!(unreviewed(path, source).is_empty());
    let raw = source.replace("TextRole::Subheadline.size()", "10.");
    assert_eq!(
        unreviewed(path, &raw),
        ["workbench/sound_object_editor/lines/graph.rs:1: shape_line"]
    );
}
