//! Blue variable and Blue opcode insertion. Grouping, order and text follow
//! Electron's csound-editor-menu.ts.
use super::InsertSnippet;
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
        "blueMixerOut (subchannel)",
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

pub(super) fn offer(mut menu: NativeMenu, target: InsertSnippet, editable: bool) -> NativeMenu {
    for group in groups(editable) {
        menu = if group.disabled {
            menu.menu_with_disabled(group.label, true, Box::new(target.clone()))
        } else {
            let rows = group
                .rows
                .iter()
                .fold(NativeMenu::new(), |menu, &(row, text)| {
                    let mut insert = target.clone();
                    insert.blue = Some(text);
                    menu.menu(row, Box::new(insert))
                });
            menu.submenu(group.label, rows)
        };
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::{OPCODES, VARIABLES, groups};

    #[test]
    fn rows_match_the_live_electron_menu() {
        let electron = include_str!(
            "../../../../../../packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-menu.ts"
        );
        let values = |field: &str| {
            electron
                .lines()
                .filter_map(|line| line.trim().strip_prefix(field)?.strip_suffix("',"))
                .filter_map(|line| line.strip_prefix(": '"))
                .collect::<Vec<_>>()
        };
        // The first eight definitions are the two Blue groups.
        let rows: Vec<_> = VARIABLES.iter().chain(OPCODES).collect();
        assert_eq!(
            values("insertText"),
            rows.iter().map(|row| row.1).collect::<Vec<_>>()
        );
        assert_eq!(
            values("label")[..rows.len()],
            rows.iter().map(|row| row.0).collect::<Vec<_>>()
        );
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
