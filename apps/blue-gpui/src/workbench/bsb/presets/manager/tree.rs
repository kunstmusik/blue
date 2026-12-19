use super::BsbPresetNode;
use std::collections::BTreeSet;

pub(super) struct Row {
    pub path: Vec<usize>,
    pub name: String,
    pub folder: bool,
    pub expanded: bool,
    pub current: bool,
    pub children: usize,
}

pub(super) fn node<'a>(
    root: Option<&'a BsbPresetNode>,
    path: &[usize],
) -> Option<&'a BsbPresetNode> {
    path.iter()
        .try_fold(root?, |node, &index| node.children.get(index))
}

pub(super) fn preset_path(root: &BsbPresetNode, id: &str) -> Option<Vec<usize>> {
    fn find(node: &BsbPresetNode, id: &str, path: &mut Vec<usize>) -> bool {
        if node.preset_id.as_deref() == Some(id) {
            return true;
        }
        for (index, child) in node.children.iter().enumerate() {
            path.push(index);
            if find(child, id, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    find(root, id, &mut path).then_some(path)
}

pub(super) fn rows(
    root: Option<&BsbPresetNode>,
    selected: Option<&str>,
    collapsed: &BTreeSet<Vec<usize>>,
) -> Vec<Row> {
    fn visit(
        node: &BsbPresetNode,
        selected: Option<&str>,
        path: &mut Vec<usize>,
        collapsed: &BTreeSet<Vec<usize>>,
        out: &mut Vec<Row>,
    ) {
        let expanded = !collapsed.contains(path);
        out.push(Row {
            path: path.clone(),
            name: node.name.clone(),
            folder: node.preset_id.is_none(),
            expanded,
            current: node
                .preset_id
                .as_deref()
                .is_some_and(|id| Some(id) == selected),
            children: node.children.len(),
        });
        if expanded {
            for (index, child) in node.children.iter().enumerate() {
                path.push(index);
                visit(child, selected, path, collapsed, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    if let Some(root) = root {
        visit(root, selected, &mut Vec::new(), collapsed, &mut out);
    } else {
        out.push(Row {
            path: Vec::new(),
            name: "Presets".into(),
            folder: true,
            expanded: true,
            current: false,
            children: 0,
        });
    }
    out
}

pub(super) fn can_move(path: &[usize], parent: &[usize], index: usize) -> bool {
    let Some((&source_index, source_parent)) = path.split_last() else {
        return false;
    };
    !parent.starts_with(path)
        && !(parent == source_parent && (index == source_index || index == source_index + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_count_interleaved_entries_and_distinguish_same_name_folders() {
        let preset = BsbPresetNode {
            name: "Soft".into(),
            preset_id: Some("p".into()),
            children: vec![],
        };
        let folder = BsbPresetNode {
            name: "Dynamics".into(),
            preset_id: None,
            children: vec![],
        };
        let root = BsbPresetNode {
            name: "Imported root".into(),
            preset_id: None,
            children: vec![
                folder.clone(),
                BsbPresetNode {
                    children: vec![preset],
                    ..folder
                },
            ],
        };
        let visible = rows(Some(&root), Some("p"), &BTreeSet::from([vec![0]]));
        assert_eq!(
            visible
                .iter()
                .map(|row| row.path.as_slice())
                .collect::<Vec<_>>(),
            [&[][..], &[0], &[1], &[1, 0]]
        );
        assert_eq!(visible[0].name, "Imported root");
        assert!(visible[3].current);
        assert_eq!(preset_path(&root, "p"), Some(vec![1, 0]));
    }

    #[test]
    fn drop_uses_pre_removal_indexes_and_rejects_recursive_moves() {
        assert!(can_move(&[0, 2], &[0], 1));
        assert!(can_move(&[0, 2], &[0], 4));
        assert!(can_move(&[0, 2], &[1], 2));
        assert!(!can_move(&[0, 2], &[0], 2));
        assert!(!can_move(&[0, 2], &[0], 3));
        assert!(!can_move(&[0], &[0, 1], 1));
        assert!(!can_move(&[], &[0, 1], 1));
    }
}
