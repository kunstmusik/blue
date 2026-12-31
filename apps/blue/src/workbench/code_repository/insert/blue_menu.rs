//! Grouping, order and inserted text follow Electron's csound-editor-menu.ts.
//! The blueMixerOut label capitalizes Subchannel to match the desktop Mixer.
use super::{super::opcodes::menu::Node, InsertSnippet};
use gpui_kit::component::native_menu::NativeMenu;

/// Each row is its label and the inserted text.
type Rows = &'static [(&'static str, &'static str)];

const VARIABLES: Rows = &[
    ("<TOTAL_DUR>", "<TOTAL_DUR>"),
    ("<RENDER_START>", "<RENDER_START>"),
    ("<PROCESSING_START>", "<PROCESSING_START>"),
    ("<INSTR_ID>", "<INSTR_ID>"),
    ("<INSTR_NAME>", "<INSTR_NAME>"),
];

const OPCODES: Rows = &[
    ("blueMixerOut", "blueMixerOut asig1 [, asig2...]"),
    (
        "blueMixerOut (Subchannel)",
        "blueMixerOut \"subchannelName\", asig1 ,asig2 [, asig3...]",
    ),
    ("blueMixerIn", "asig1 [, asig2...] blueMixerIn"),
];

pub(super) struct Group {
    pub(super) label: &'static str,
    pub(super) rows: Rows,
    pub(super) disabled: bool,
}

/// The Blue submenus in menu order. Every Csound editor offers both, scores too.
pub(super) fn groups(editable: bool) -> [Group; 2] {
    [("Blue Variables", VARIABLES), ("Blue Opcodes", OPCODES)].map(|(label, rows)| Group {
        label,
        rows,
        disabled: !editable,
    })
}

/// A row's label, whether it is disabled and the manual page it opens.
pub(super) type Row = (&'static str, bool, Option<String>);

const OPCODES_LABEL: &str = "Opcodes";
const MANUAL_LABEL: &str = "Open Manual";

/// The rows before Cut. The opcodes sit between the two Blue groups. Open
/// Manual needs a page at the caret, also in a read-only editor.
pub(super) fn rows(editable: bool, page: Option<String>) -> [Row; 4] {
    let [variables, blue] = groups(editable).map(|group| (group.label, group.disabled, None));
    [
        variables,
        (OPCODES_LABEL, !editable, None),
        blue,
        (MANUAL_LABEL, page.is_none(), page),
    ]
}

/// Adds `rows` with their submenus to `menu`.
pub(super) fn offer(
    mut menu: NativeMenu,
    target: InsertSnippet,
    rows: [Row; 4],
    opcodes: &[Node],
) -> NativeMenu {
    for (label, disabled, page) in rows {
        if label == MANUAL_LABEL {
            let mut manual = target.clone();
            manual.manual = page.map(Into::into);
            menu = menu
                .separator()
                .menu_with_disabled(label, disabled, Box::new(manual));
        } else if disabled {
            menu = menu.menu_with_disabled(label, true, Box::new(target.clone()));
        } else if label == OPCODES_LABEL {
            let submenu = super::super::opcodes::menu::native(opcodes, &target);
            menu = menu.submenu(label, submenu);
        } else if let Some(group) = groups(true).into_iter().find(|g| g.label == label) {
            let submenu = group
                .rows
                .iter()
                .fold(NativeMenu::new(), |menu, &(row, text)| {
                    let mut insert = target.clone();
                    insert.insert = Some(text.into());
                    menu.menu(row, Box::new(insert))
                });
            menu = menu.submenu(label, submenu);
        }
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::{OPCODES, VARIABLES, groups};

    #[test]
    fn blue_groups_keep_their_labels_order_and_rows() {
        let labels = [
            "<TOTAL_DUR>",
            "<RENDER_START>",
            "<PROCESSING_START>",
            "<INSTR_ID>",
            "<INSTR_NAME>",
            "blueMixerOut",
            "blueMixerOut (Subchannel)",
            "blueMixerIn",
        ];
        let texts = [
            "<TOTAL_DUR>",
            "<RENDER_START>",
            "<PROCESSING_START>",
            "<INSTR_ID>",
            "<INSTR_NAME>",
            "blueMixerOut asig1 [, asig2...]",
            "blueMixerOut \"subchannelName\", asig1 ,asig2 [, asig3...]",
            "asig1 [, asig2...] blueMixerIn",
        ];
        let rows: Vec<_> = VARIABLES.iter().chain(OPCODES).copied().collect();
        assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), labels);
        assert_eq!(rows.iter().map(|row| row.1).collect::<Vec<_>>(), texts);
        for editable in [true, false] {
            let groups = groups(editable);
            assert_eq!(
                groups.each_ref().map(|group| group.label),
                ["Blue Variables", "Blue Opcodes"]
            );
            assert!(groups.iter().all(|group| group.disabled != editable));
            assert_eq!(groups.map(|group| group.rows), [VARIABLES, OPCODES]);
        }
    }
}
