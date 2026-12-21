//! Short-lived input tree. Paths are indexed before project migrations.
//! Only validated domain types survive a successful read.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Result<T> = std::result::Result<T, Box<Issue>>;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Issue {
    pub code: String,
    pub severity: &'static str,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub message: String,
    pub recovery: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

impl Issue {
    fn syntax(message: String, pos: roxmltree::TextPos) -> Box<Self> {
        Box::new(Self {
            code: "syntax".into(),
            severity: "error",
            path: "/".into(),
            member: None,
            value: None,
            message,
            recovery: "Repair the XML syntax and retry; no candidate was loaded.".into(),
            line: Some(pos.row),
            column: Some(pos.col),
        })
    }
    pub(super) fn warning(mut self) -> Self {
        self.severity = "warning";
        self
    }
}

#[derive(Clone, Debug)]
pub(super) struct Element {
    pub name: String,
    pub path: String,
    pub(super) attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub content: String,
}

// Whitespace and text count as nodes. The largest bundled canonical project
// has 315,771. Limit aggregate path expansion as well as any single path.
pub(super) const MAX_ELEMENT_DEPTH: u32 = 64;
pub(super) const MAX_NODES: u32 = 350_000;
const MAX_PATH_BYTES: usize = 24 * 1024 * 1024;

impl Element {
    pub(super) fn parsed_document(xml: &str) -> Result<roxmltree::Document<'_>> {
        roxmltree::Document::parse_with_options(
            xml,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: MAX_NODES,
                ..Default::default()
            },
        )
        .map_err(|err| Issue::syntax(err.to_string(), err.pos()))
    }

    pub fn parse(xml: &str) -> Result<Self> {
        let doc = Self::parsed_document(xml)?;
        let root = doc.root_element();
        let mut path_budget = MAX_PATH_BYTES;
        Self::build(
            root,
            format!("/{}", root.tag_name().name()),
            0,
            &mut path_budget,
        )
    }

    pub fn container(name: &str, path: String) -> Self {
        Self {
            name: name.to_owned(),
            path,
            attributes: vec![],
            children: vec![],
            content: String::new(),
        }
    }

    fn build(
        node: roxmltree::Node<'_, '_>,
        path: String,
        depth: u32,
        path_budget: &mut usize,
    ) -> Result<Self> {
        let mut element = Self::container(node.tag_name().name(), path);
        if depth > MAX_ELEMENT_DEPTH || element.path.len() > 4096 {
            return Err(element.unsupported("project nesting or element name length"));
        }
        *path_budget = path_budget.checked_sub(element.path.len()).ok_or_else(|| {
            Issue::syntax(
                "XML diagnostic path budget exceeded".into(),
                node.document().text_pos_at(node.range().start),
            )
        })?;
        if node.namespaces().next().is_some()
            || node.tag_name().namespace().is_some()
            || node.attributes().any(|a| a.namespace().is_some())
        {
            return Err(element.unsupported("XML namespaces"));
        }
        element.attributes = node
            .attributes()
            .map(|a| (a.name().to_owned(), a.value().to_owned()))
            .collect();
        let mut counts = BTreeMap::new();
        for child in node.children() {
            if child.is_element() {
                let name = child.tag_name().name();
                let index = counts.entry(name).or_insert(0);
                *index += 1;
                let child_path = format!("{}/{name}[{index}]", element.path);
                element
                    .children
                    .push(Self::build(child, child_path, depth + 1, path_budget)?);
            } else if child.is_text() {
                element.content.push_str(child.text().unwrap_or_default());
            }
        }
        Ok(element)
    }

    pub fn issue(
        &self,
        code: &str,
        member: Option<&str>,
        value: Option<&str>,
        message: &str,
        recovery: &str,
    ) -> Box<Issue> {
        let path = match member {
            Some(key) if key.starts_with('@') => format!("{}/{key}", self.path),
            _ => self.path.clone(),
        };
        Box::new(Issue {
            code: code.into(),
            severity: "error",
            path,
            member: member.map(String::from),
            value: value.map(String::from),
            message: message.into(),
            recovery: recovery.into(),
            line: None,
            column: None,
        })
    }

    pub fn unsupported(&self, what: &str) -> Box<Issue> {
        self.issue(
            "unsupported",
            Some(&self.name),
            None,
            &format!("Unsupported {what} in this project subset."),
            "Keep the original project and open it in the full Blue editor.",
        )
    }

    pub fn shape(&self, attrs: &[&str], children: &[&str], repeated: &[&str]) -> Result<()> {
        self.validate(attrs, children, repeated, false)
    }

    pub(super) fn validate(
        &self,
        attrs: &[&str],
        children: &[&str],
        repeated: &[&str],
        scalar: bool,
    ) -> Result<()> {
        for (name, value) in &self.attributes {
            if !attrs.contains(&name.as_str()) {
                return Err(self.issue(
                    "member",
                    Some(&format!("@{name}")),
                    Some(value),
                    &format!("Unexpected attribute {name}."),
                    "Remove or convert the unsupported attribute in a compatible editor.",
                ));
            }
        }
        if !scalar && !self.content.trim().is_empty() {
            let sample: String = self.content.chars().take(120).collect();
            return Err(self.issue(
                "value",
                Some("#text"),
                Some(&sample),
                "Container contains meaningful direct text.",
                "Move the text to a supported scalar field.",
            ));
        }
        let mut seen = BTreeSet::new();
        for child in &self.children {
            let name = child.name.as_str();
            if !children.contains(&name) {
                return Err(child.issue(
                    "member",
                    Some(name),
                    None,
                    &format!("Unexpected element {name}."),
                    "Remove or convert the unsupported element in a compatible editor.",
                ));
            }
            if !repeated.contains(&name) && !seen.insert(name) {
                return Err(child.issue(
                    "cardinality",
                    Some(name),
                    None,
                    &format!("Duplicate singleton {name}."),
                    "Keep one unambiguous value.",
                ));
            }
        }
        Ok(())
    }

    pub fn one(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|e| e.name == name)
    }
    pub fn many<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |e| e.name == name)
    }
    pub fn required(&self, name: &str) -> Result<&Self> {
        self.one(name).ok_or_else(|| {
            self.issue(
                "cardinality",
                Some(name),
                None,
                &format!("Missing required {name}."),
                "Restore the required section before loading.",
            )
        })
    }
    pub fn take(&mut self, name: &str) -> Option<Self> {
        let index = self.children.iter().position(|e| e.name == name)?;
        Some(self.children.remove(index))
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    pub fn require_attr(&self, name: &str) -> Result<&str> {
        self.attr(name).ok_or_else(|| {
            self.issue(
                "member",
                Some(&format!("@{name}")),
                None,
                &format!("Missing required attribute {name}."),
                "Restore the required attribute.",
            )
        })
    }

    pub fn text(&self) -> Result<&str> {
        self.validate(&[], &[], &[], true)?;
        Ok(&self.content)
    }
    pub fn string_or(&self, name: &str, default: &str) -> Result<String> {
        Ok(self
            .one(name)
            .map(Self::text)
            .transpose()?
            .unwrap_or(default)
            .to_owned())
    }
    pub fn bool_or(&self, name: &str, default: bool) -> Result<bool> {
        Ok(self
            .one(name)
            .map(Self::boolean)
            .transpose()?
            .unwrap_or(default))
    }
    pub fn boolean(&self) -> Result<bool> {
        self.parse_bool(self.text()?, "#text")
    }
    pub fn attr_bool(&self, name: &str) -> Result<bool> {
        self.parse_bool(self.require_attr(name)?, &format!("@{name}"))
    }
    fn parse_bool(&self, value: &str, member: &str) -> Result<bool> {
        match value.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(self.issue(
                "value",
                Some(member),
                Some(value),
                "Expected true or false.",
                "Supply a boolean token.",
            )),
        }
    }
    pub fn number(&self) -> Result<f64> {
        self.parse_number(self.text()?, "#text")
    }
    pub fn attr_number(&self, name: &str) -> Result<f64> {
        self.parse_number(self.require_attr(name)?, &format!("@{name}"))
    }
    pub(super) fn parse_number(&self, value: &str, member: &str) -> Result<f64> {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| {
                self.issue(
                    "value",
                    Some(member),
                    Some(value),
                    "Expected a complete finite numeric token.",
                    "Supply a finite decimal number without trailing content.",
                )
            })
    }
    pub fn integer(&self, min: i64, max: i64) -> Result<i64> {
        self.parse_int(self.text()?, "#text", min, max)
    }
    pub fn attr_int(&self, name: &str, min: i64, max: i64) -> Result<i64> {
        self.parse_int(self.require_attr(name)?, &format!("@{name}"), min, max)
    }
    pub(super) fn parse_int(&self, value: &str, member: &str, min: i64, max: i64) -> Result<i64> {
        value
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| {
                self.issue(
                    "value",
                    Some(member),
                    Some(value),
                    &format!("Expected an exact integer between {min} and {max}."),
                    "Supply an integer within the supported range.",
                )
            })
    }
}

pub(super) fn number(v: f64) -> String {
    ryu_js::Buffer::new().format_finite(v).to_owned()
}
pub(super) fn double(v: f64) -> String {
    let mut text = number(v);
    if !text.contains(['.', 'e']) {
        text.push_str(".0");
    }
    text
}

pub(super) fn valid_text(value: &str) -> bool {
    value.chars().all(|ch| {
        matches!(ch, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
    })
}

/// Domain writers supply canonical section and attribute order. Empty text
/// has an explicit closing tag, unlike a childless container.
#[derive(Default)]
pub(super) struct Writer {
    out: String,
    depth: usize,
    pub(super) preserve_font_size: bool,
}
impl Writer {
    pub(super) fn for_effect_transfer() -> Self {
        Self {
            preserve_font_size: true,
            ..Self::default()
        }
    }

    pub fn finish(self) -> String {
        debug_assert_eq!(self.depth, 0);
        self.out
    }
    fn escaped(&mut self, value: &str, attribute: bool) {
        debug_assert!(valid_text(value));
        for ch in value.chars() {
            match ch {
                '&' => self.out.push_str("&amp;"),
                '<' => self.out.push_str("&lt;"),
                '>' => self.out.push_str("&gt;"),
                '\r' => self.out.push_str("&#13;"),
                '\t' if attribute => self.out.push_str("&#9;"),
                '\n' if attribute => self.out.push_str("&#10;"),
                '"' if attribute => self.out.push_str("&quot;"),
                _ => self.out.push(ch),
            }
        }
    }
    fn start(&mut self, name: &str, attrs: &[(&str, &str)]) {
        self.out.push_str(&"  ".repeat(self.depth));
        self.out.push('<');
        self.out.push_str(name);
        for (key, value) in attrs {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            self.escaped(value, true);
            self.out.push('"');
        }
    }
    pub fn open(&mut self, name: &str, attrs: &[(&str, &str)]) {
        self.start(name, attrs);
        self.out.push_str(">\n");
        self.depth += 1;
    }
    pub fn close(&mut self, name: &str) {
        self.depth -= 1;
        self.out.push_str(&"  ".repeat(self.depth));
        self.end(name);
    }
    fn end(&mut self, name: &str) {
        self.out.push_str("</");
        self.out.push_str(name);
        self.out.push_str(">\n");
    }
    pub fn empty(&mut self, name: &str, attrs: &[(&str, &str)]) {
        self.start(name, attrs);
        self.out.push_str("/>\n");
    }
    pub fn leaf(&mut self, name: &str, value: impl ToString) {
        self.leaf_with_attrs(name, &[], &value.to_string());
    }
    pub fn leaf_with_attrs(&mut self, name: &str, attrs: &[(&str, &str)], value: &str) {
        self.start(name, attrs);
        self.out.push('>');
        self.escaped(value, false);
        self.end(name);
    }
}
