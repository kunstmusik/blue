//! Java Blue customAccelerators exchange format. The ordered model and
//! canonical spelling follow @blue/data's MIT code-repository codec.
use super::{Content, Error, MAX_DEPTH, Node, ROOT_ID, ROOT_NAME, validate};

pub(super) const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_XML_NODES: u32 = 100_000;
const ROOT: &str = "customAccelerators";
const GROUP: &str = "customGroup";
const SNIPPET: &str = "customAccelerator";
type Element<'a, 'b> = roxmltree::Node<'a, 'b>;

pub(super) fn decode(xml: &str) -> Result<(Node, usize), Error> {
    if xml.len() > MAX_BYTES {
        return Err(Error::Xml("the document exceeds its size limit.".into()));
    }
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|error| Error::Xml(format!("invalid XML at {}.", error.pos())))?;
    let element = doc.root_element();
    if element.tag_name().name() != ROOT {
        return Err(invalid(element, "expected <customAccelerators>"));
    }
    let mut nodes = 0;
    let root = container(element, 0, &mut nodes)?;
    validate(&root)?;
    Ok((root, nodes))
}

fn invalid(element: Element<'_, '_>, message: &str) -> Error {
    Error::Xml(format!(
        "{message} at {}.",
        element.document().text_pos_at(element.range().start)
    ))
}

fn shape(element: Element<'_, '_>, allowed: Option<&str>) -> Result<(), Error> {
    if element.tag_name().namespace().is_some() || element.namespaces().next().is_some() {
        return Err(invalid(element, "XML namespaces are unsupported"));
    }
    if element
        .attributes()
        .any(|attr| attr.namespace().is_some() || Some(attr.name()) != allowed)
    {
        return Err(invalid(element, "unexpected attribute"));
    }
    Ok(())
}

fn no_container_text(element: Element<'_, '_>) -> Result<(), Error> {
    if element
        .children()
        .filter(|child| child.is_text())
        .filter_map(|child| child.text())
        .any(|text| {
            !text
                .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
                .is_empty()
        })
    {
        return Err(invalid(element, "unexpected container text"));
    }
    Ok(())
}

fn id(prefix: &str, nodes: &mut usize) -> String {
    *nodes += 1;
    format!("{prefix}-0000-4000-8000-{:012x}", *nodes)
}

fn container(element: Element<'_, '_>, depth: usize, nodes: &mut usize) -> Result<Node, Error> {
    if depth > MAX_DEPTH {
        return Err(invalid(element, "tree nesting exceeds 64 levels"));
    }
    let root = depth == 0;
    shape(element, (!root).then_some("name"))?;
    no_container_text(element)?;
    let (id, name) = if root {
        (ROOT_ID.into(), ROOT_NAME.into())
    } else {
        let name = element
            .attribute("name")
            .ok_or_else(|| invalid(element, "missing group name"))?;
        (id("10000000", nodes), name.to_owned())
    };
    let children = element
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|child| match child.tag_name().name() {
            GROUP => container(child, depth + 1, nodes),
            SNIPPET if depth < MAX_DEPTH => snippet(child, nodes),
            SNIPPET => Err(invalid(child, "tree nesting exceeds 64 levels")),
            _ => Err(invalid(child, "unexpected repository element")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let content = if root {
        Content::Root(children)
    } else {
        Content::Group(children)
    };
    Ok(Node { id, name, content })
}

fn snippet(element: Element<'_, '_>, nodes: &mut usize) -> Result<Node, Error> {
    shape(element, None)?;
    no_container_text(element)?;
    let mut name = None;
    let mut code = None;
    for child in element.children().filter(roxmltree::Node::is_element) {
        let slot = match child.tag_name().name() {
            "name" => &mut name,
            "signature" => &mut code,
            _ => return Err(invalid(child, "unexpected snippet element")),
        };
        if slot.is_some() {
            return Err(invalid(child, "duplicate snippet element"));
        }
        shape(child, None)?;
        if child.children().any(|node| node.is_element()) {
            return Err(invalid(child, "snippet text cannot contain elements"));
        }
        *slot = Some(
            child
                .children()
                .filter_map(|node| if node.is_text() { node.text() } else { None })
                .collect::<String>(),
        );
    }
    let (Some(name), Some(code)) = (name, code) else {
        return Err(invalid(element, "expected one <name> and one <signature>"));
    };
    Ok(Node {
        id: id("20000000", nodes),
        name,
        content: Content::Snippet(code),
    })
}

pub(super) fn encode(root: &Node) -> Result<String, Error> {
    validate(root)?;
    let mut writer = Writer::default();
    writer.push("<?xml version='1.0' encoding='UTF-8'?>\n<customAccelerators>\n")?;
    for child in root.children() {
        writer.node(child)?;
    }
    writer.push("</customAccelerators>\n")?;
    // The same parser must be able to reopen every emitted exchange file,
    // including its aggregate node budget and XML character rules.
    decode(&writer.text)?;
    Ok(writer.text)
}

#[derive(Default)]
struct Writer {
    text: String,
}

impl Writer {
    fn push(&mut self, text: &str) -> Result<(), Error> {
        if self.text.len() + text.len() > MAX_BYTES {
            return Err(Error::Xml("the document exceeds its size limit.".into()));
        }
        self.text.push_str(text);
        Ok(())
    }

    fn escaped(&mut self, text: &str, attribute: bool) -> Result<(), Error> {
        let mut start = 0;
        for (i, ch) in text.char_indices() {
            let escaped = match ch {
                '&' => "&amp;",
                '<' => "&lt;",
                '>' if !attribute && text[..i].ends_with("]]") => "&gt;",
                '"' if attribute => "&quot;",
                // A conventional XML reader normalizes literal line endings
                // and whitespace in attributes. Character references preserve
                // these significant stored values without changing ordinary text.
                '\r' => "&#13;",
                '\n' if attribute => "&#10;",
                '\t' if attribute => "&#9;",
                _ => continue,
            };
            self.push(&text[start..i])?;
            self.push(escaped)?;
            start = i + ch.len_utf8();
        }
        self.push(&text[start..])
    }

    fn node(&mut self, node: &Node) -> Result<(), Error> {
        match &node.content {
            Content::Group(children) => {
                self.push("  <customGroup name=\"")?;
                self.escaped(&node.name, true)?;
                self.push("\">\n")?;
                for child in children {
                    self.node(child)?;
                }
                self.push("  </customGroup>\n")
            }
            Content::Snippet(code) => {
                self.push("    <customAccelerator>\n      <name>")?;
                self.escaped(&node.name, false)?;
                self.push("</name>\n      <signature>")?;
                self.escaped(code, false)?;
                self.push("</signature>\n    </customAccelerator>\n")
            }
            Content::Root(_) => Err(Error::Invalid("additional root.")),
        }
    }
}

#[cfg(test)]
mod tests;
