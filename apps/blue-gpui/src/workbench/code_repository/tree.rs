use super::*;
use blue_host::code_repository::MAX_DEPTH;

#[derive(Clone)]
pub(super) enum Action {
    AddGroup,
    AddSnippet,
    Rename,
    Remove,
    Step(isize),
    Move(String),
    CopyCode,
}

pub(super) fn parent_of<'a>(node: &'a Node, id: &str) -> Option<(&'a Node, usize)> {
    if let Some(index) = node.children().iter().position(|child| child.id == id) {
        return Some((node, index));
    }
    node.children()
        .iter()
        .find_map(|child| parent_of(child, id))
}

pub(super) fn depth_of(node: &Node, id: &str) -> Option<usize> {
    if node.id == id {
        return Some(0);
    }
    node.children()
        .iter()
        .find_map(|child| depth_of(child, id).map(|depth| depth + 1))
}

fn height(node: &Node) -> usize {
    node.children()
        .iter()
        .map(|child| height(child) + 1)
        .max()
        .unwrap_or(0)
}

pub(super) fn can_move(root: &Node, id: &str, destination: &str) -> bool {
    let Some((parent, index)) = parent_of(root, id) else {
        return false;
    };
    let node = &parent.children()[index];
    if parent.id == destination || node.find(destination).is_some() {
        return false;
    }
    root.find(destination)
        .is_some_and(|node| !matches!(node.content, Content::Snippet(_)))
        && depth_of(root, destination).is_some_and(|depth| depth + 1 + height(node) <= MAX_DEPTH)
}

fn move_to(root: &mut Node, id: &str, destination: &str) {
    if !can_move(root, id, destination) {
        return;
    }
    let Some((parent, index)) = parent_of(root, id) else {
        return;
    };
    let parent = parent.id.clone();
    // The destination was verified outside this subtree while borrowing the same tree.
    if let Some(children) = root.find_mut(&parent).and_then(Node::children_mut) {
        let node = children.remove(index);
        if let Some(children) = root.find_mut(destination).and_then(Node::children_mut) {
            children.push(node);
        }
    }
}

pub(super) fn next_id(root: &Node, revision: i64, serial: &mut u64) -> String {
    loop {
        *serial += 1;
        let candidate = format!("gpui-{revision}-{serial}");
        if root.find(&candidate).is_none() {
            return candidate;
        }
    }
}

impl Editor {
    pub(super) fn click_row(
        &mut self,
        id: String,
        double_click: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.dialog.is_none() || (self.insertion.is_none() && !self.settle(cx)) {
            return;
        }
        if self.selected != id {
            self.select(id.clone(), window, cx);
        }
        if double_click && self.insertion.is_none() {
            self.rename(window, cx);
        } else if self
            .root
            .as_ref()
            .and_then(|root| root.find(&id))
            .is_some_and(|node| !matches!(node.content, Content::Snippet(_)))
        {
            if !self.collapsed.remove(&id) {
                self.collapsed.insert(id);
            }
            cx.notify();
        } else if double_click {
            self.insert_snippet(window, cx);
        }
    }

    pub(super) fn action(
        &mut self,
        id: &str,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.insertion.is_some() || self.pending || self.dialog.is_none() || !self.settle(cx) {
            return;
        }
        let Some(root) = &mut self.root else {
            return;
        };
        if root.find(id).is_none() {
            return;
        }
        let Some(baseline) = &self.baseline else {
            return;
        };
        let mut select = id.to_owned();
        let mut rename = false;
        match action {
            Action::AddGroup | Action::AddSnippet => {
                if depth_of(root, id).is_none_or(|depth| depth >= MAX_DEPTH) {
                    self.error = Some("The repository allows up to 64 nested levels.".into());
                    cx.notify();
                    return;
                }
                let new_id = next_id(root, baseline.revision, &mut self.serial);
                let Some(children) = root.find_mut(id).and_then(Node::children_mut) else {
                    return;
                };
                let (name, content) = match action {
                    Action::AddGroup => ("New Group", Content::Group(Vec::new())),
                    _ => ("New Code Snippet", Content::Snippet(String::new())),
                };
                children.push(Node {
                    id: new_id.clone(),
                    name: name.into(),
                    content,
                });
                self.collapsed.remove(id);
                select = new_id;
                rename = true;
            }
            Action::Remove | Action::Step(_) => {
                let Some((parent, index)) = parent_of(root, id) else {
                    return;
                };
                let parent = parent.id.clone();
                let Some(siblings) = root.find_mut(&parent).and_then(Node::children_mut) else {
                    return;
                };
                match action {
                    Action::Step(delta) => {
                        if let Some(to) = index
                            .checked_add_signed(delta)
                            .filter(|&to| to < siblings.len())
                        {
                            siblings.swap(index, to);
                        }
                    }
                    _ => {
                        siblings.remove(index);
                        select = parent;
                    }
                }
            }
            Action::Move(destination) => {
                move_to(root, id, &destination);
                self.collapsed.remove(&destination);
            }
            Action::Rename => rename = true,
            Action::CopyCode => {
                if let Some(Node {
                    content: Content::Snippet(code),
                    ..
                }) = root.find(id)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                }
            }
        }
        self.refresh_dirty();
        if self.selected != select {
            self.select(select, window, cx);
        }
        if rename {
            self.rename(window, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Content, Node, ROOT_ID, move_to};

    #[test]
    fn groups_move_without_rekeying_and_cannot_move_into_their_descendants() {
        let group = Node {
            id: "parent".into(),
            name: "parent".into(),
            content: Content::Group(vec![Node {
                id: "child".into(),
                name: "child".into(),
                content: Content::Group(Vec::new()),
            }]),
        };
        let mut root = Node {
            id: ROOT_ID.into(),
            name: "Code Repository".into(),
            content: Content::Root(vec![group.clone()]),
        };
        move_to(&mut root, "parent", "child");
        assert_eq!(root.children(), &[group]);
        move_to(&mut root, "child", ROOT_ID);
        assert!(root.children()[0].children().is_empty());
        assert_eq!(root.children()[1].id, "child");
        assert_eq!(root.children()[0].id, "parent");
    }
}
