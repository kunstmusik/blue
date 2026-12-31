//! Original iterative HTML `<article>` reducer for Csound manual opcode pages.
//!
//! Drops scripts, styles, embedded content, media, forms, and link targets, and
//! escapes Markdown syntax (including GFM autolink and entity triggers) in
//! non-code text nodes so reduced output cannot inject links or markup into the
//! editor's hover view.

use super::{MAX_REDUCED_BYTES, ManualError, ManualPage};

const MAX_DEPTH: usize = 256;
const MAX_SUMMARY_CHARS: usize = 320;
const MAX_ENTITY_SCAN_BYTES: usize = 17;

const DROP_ELEMENTS: &[&str] = &[
    "script", "style", "noscript", "template", "iframe", "object", "svg", "math", "canvas",
    "audio", "video", "form", "button", "select", "textarea", "applet", "frame", "frameset",
    "portal", "dialog", "map", "picture",
];

const VOID_DROP_ELEMENTS: &[&str] = &[
    "embed", "input", "img", "source", "track", "area", "param", "meta", "link", "base",
];

const RAW_TEXT_ELEMENTS: &[&str] = &["script", "style", "textarea", "title"];

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub(super) fn reduce_article(html: &str) -> Result<ManualPage, ManualError> {
    let Some(article_slice) = find_first_article(html) else {
        return Err(ManualError::MissingArticle);
    };
    let mut reducer = Reducer::new();
    reducer.process(article_slice);
    reducer.finish()
}

/// Locate the inner HTML of the first `<article ...>...</article>` element,
/// skipping comments, declarations, and raw-text elements outside `<article>`.
fn find_first_article(html: &str) -> Option<&str> {
    let bytes = html.as_bytes();
    let mut pos = 0;
    let mut article_start = None;
    let mut article_depth = 0usize;

    while pos < bytes.len() {
        let Some(rel_lt) = bytes[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        let lt = pos + rel_lt;
        let rest = &html[lt..];

        if let Some(after) = rest.strip_prefix("<!--") {
            pos = lt + 4 + after.find("-->").map_or(after.len(), |i| i + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            pos = lt + 2 + rest[2..].find('>').map_or(rest.len() - 2, |i| i + 1);
            continue;
        }

        let (tag, end) = match parse_tag(html, lt) {
            TagScan::Tag(tag, end) => (tag, end),
            TagScan::NotTag => {
                pos = lt + 1;
                continue;
            }
            TagScan::Eof => break,
        };
        let name = tag.name.to_ascii_lowercase();
        if !tag.closing && RAW_TEXT_ELEMENTS.contains(&name.as_str()) {
            pos = skip_raw_text(html, end, &name);
            continue;
        }

        if name == "article" {
            if !tag.closing {
                if article_start.is_none() {
                    if !tag.self_closing {
                        article_start = Some(end);
                        article_depth = 1;
                    }
                } else if !tag.self_closing {
                    article_depth = article_depth.saturating_add(1);
                }
            } else if article_start.is_some() {
                article_depth = article_depth.saturating_sub(1);
                if article_depth == 0 {
                    return article_start.map(|start| &html[start..lt]);
                }
            }
        }
        pos = end;
    }

    article_start.map(|start| &html[start..])
}

#[derive(Clone, Debug)]
struct ParsedTag<'a> {
    name: &'a str,
    closing: bool,
    self_closing: bool,
    is_headerlink: bool,
}

enum TagScan<'a> {
    Tag(ParsedTag<'a>, usize),
    NotTag,
    Eof,
}

fn parse_tag(html: &str, lt: usize) -> TagScan<'_> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = lt + 1;
    if i >= len {
        return TagScan::Eof;
    }
    let closing = bytes[i] == b'/';
    if closing {
        i += 1;
        if i >= len {
            return TagScan::Eof;
        }
    }
    let name_start = i;
    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b':') {
        i += 1;
    }
    if i == name_start {
        return TagScan::NotTag;
    }
    let name = &html[name_start..i];
    let mut is_headerlink = false;
    let mut self_closing = false;

    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            return TagScan::Eof;
        }
        if bytes[i] == b'>' {
            return TagScan::Tag(
                ParsedTag {
                    name,
                    closing,
                    self_closing,
                    is_headerlink,
                },
                i + 1,
            );
        }
        if bytes[i] == b'/' {
            self_closing = true;
            i += 1;
            continue;
        }
        self_closing = false;
        let attr_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let attr_name = &html[attr_start..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let attr_value = if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                return TagScan::Eof;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != quote {
                    i += 1;
                }
                if i >= len {
                    return TagScan::Eof;
                }
                let val = &html[v_start..i];
                i += 1;
                Some(val)
            } else {
                let v_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                Some(&html[v_start..i])
            }
        } else {
            None
        };
        if !closing
            && name.eq_ignore_ascii_case("a")
            && attr_name.eq_ignore_ascii_case("class")
            && let Some(val) = attr_value
            && val.split_ascii_whitespace().any(|tok| tok == "headerlink")
        {
            is_headerlink = true;
        }
    }
    TagScan::Eof
}

fn skip_raw_text(html: &str, start: usize, tag_lower: &str) -> usize {
    let bytes = html.as_bytes();
    let tag_bytes = tag_lower.as_bytes();
    let mut pos = start;
    while pos < bytes.len() {
        let Some(rel_lt) = bytes[pos..].iter().position(|&b| b == b'<') else {
            return bytes.len();
        };
        let lt = pos + rel_lt;
        if lt + 2 + tag_bytes.len() <= bytes.len()
            && bytes[lt + 1] == b'/'
            && bytes[lt + 2..lt + 2 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
        {
            let after = lt + 2 + tag_bytes.len();
            if after < bytes.len()
                && (bytes[after] == b'>'
                    || bytes[after] == b'/'
                    || bytes[after].is_ascii_whitespace())
            {
                return bytes[after..]
                    .iter()
                    .position(|&b| b == b'>')
                    .map_or(bytes.len(), |r| after + r + 1);
            }
        }
        pos = lt + 1;
    }
    bytes.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListKind {
    Unordered,
    Ordered(usize),
}

struct TableState {
    rows: Vec<Vec<String>>,
    current_row: Option<Vec<String>>,
    current_cell: Option<String>,
}

struct Reducer {
    out: String,
    truncated: bool,
    open_stack: Vec<String>,
    drop_stack: Vec<String>,
    headerlink_depth: usize,
    pre_depth: usize,
    pre_buf: String,
    code_depth: usize,
    code_buf: String,
    heading_level: Option<u8>,
    p_depth: usize,
    capture_summary: bool,
    summary_buf: String,
    summary: Option<String>,
    lists: Vec<ListKind>,
    dt_depth: usize,
    dd_depth: usize,
    table: Option<TableState>,
    pending_space: bool,
    at_line_start: bool,
    at_block_break: bool,
}

impl Reducer {
    fn new() -> Self {
        Self {
            out: String::new(),
            truncated: false,
            open_stack: Vec::new(),
            drop_stack: Vec::new(),
            headerlink_depth: 0,
            pre_depth: 0,
            pre_buf: String::new(),
            code_depth: 0,
            code_buf: String::new(),
            heading_level: None,
            p_depth: 0,
            capture_summary: false,
            summary_buf: String::new(),
            summary: None,
            lists: Vec::new(),
            dt_depth: 0,
            dd_depth: 0,
            table: None,
            pending_space: false,
            at_line_start: true,
            at_block_break: true,
        }
    }

    fn dropping(&self) -> bool {
        !self.drop_stack.is_empty() || self.headerlink_depth > 0
    }

    fn process(&mut self, html: &str) {
        let bytes = html.as_bytes();
        let mut pos = 0;

        while pos < bytes.len() && !self.truncated {
            let Some(rel_lt) = bytes[pos..].iter().position(|&b| b == b'<') else {
                self.emit_text(&html[pos..]);
                break;
            };
            let lt = pos + rel_lt;
            if lt > pos {
                self.emit_text(&html[pos..lt]);
            }
            if self.truncated {
                break;
            }
            let rest = &html[lt..];
            if let Some(after) = rest.strip_prefix("<!--") {
                pos = lt + 4 + after.find("-->").map_or(after.len(), |i| i + 3);
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                pos = lt + 2 + rest[2..].find('>').map_or(rest.len() - 2, |i| i + 1);
                continue;
            }
            let (tag, end) = match parse_tag(html, lt) {
                TagScan::Tag(tag, end) => (tag, end),
                TagScan::NotTag => {
                    self.emit_text("<");
                    pos = lt + 1;
                    continue;
                }
                TagScan::Eof => break,
            };
            let name = tag.name.to_ascii_lowercase();
            if !tag.closing && RAW_TEXT_ELEMENTS.contains(&name.as_str()) {
                pos = skip_raw_text(html, end, &name);
                continue;
            }
            if tag.closing {
                self.close_tag(&name);
            } else {
                self.open_tag(&name, tag.self_closing, tag.is_headerlink);
            }
            pos = end;
        }
    }

    fn open_tag(&mut self, name: &str, self_closing: bool, is_headerlink: bool) {
        if !self.drop_stack.is_empty() {
            if !self_closing && !VOID_ELEMENTS.contains(&name) && self.drop_stack.len() < MAX_DEPTH
            {
                self.drop_stack.push(name.to_owned());
            }
            return;
        }
        if is_headerlink {
            if !self_closing {
                self.headerlink_depth = self.headerlink_depth.saturating_add(1);
            }
            return;
        }
        if self.headerlink_depth > 0 {
            if name == "a" && !self_closing {
                self.headerlink_depth = self.headerlink_depth.saturating_add(1);
            }
            return;
        }
        if VOID_DROP_ELEMENTS.contains(&name) {
            return;
        }
        if DROP_ELEMENTS.contains(&name) {
            if !self_closing && self.drop_stack.len() < MAX_DEPTH {
                self.drop_stack.push(name.to_owned());
            }
            return;
        }
        if VOID_ELEMENTS.contains(&name) {
            match name {
                "br" => {
                    if self.pre_depth > 0 {
                        self.pre_buf.push('\n');
                    } else if let Some(cell) =
                        self.table.as_mut().and_then(|t| t.current_cell.as_mut())
                    {
                        cell.push(' ');
                    } else {
                        self.push_raw("\n");
                        self.at_line_start = true;
                        self.pending_space = false;
                        if self.capture_summary && !self.summary_buf.ends_with(' ') {
                            self.summary_buf.push(' ');
                        }
                    }
                }
                "hr" if self.table.is_none() && self.pre_depth == 0 => {
                    self.block_break();
                    self.push_raw("---\n");
                    self.at_line_start = true;
                    self.at_block_break = false;
                    self.block_break();
                }
                _ => {}
            }
            return;
        }
        if self_closing || self.open_stack.len() >= MAX_DEPTH {
            return;
        }
        self.open_stack.push(name.to_owned());

        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if self.table.is_none() => {
                self.flush_code_if_needed();
                self.block_break();
                let raw_level = name.as_bytes()[1] - b'0';
                // Map h1 -> ###, h2 -> ####, etc. so hover headings fit compactly.
                let level = raw_level.saturating_add(2).min(6);
                self.heading_level = Some(level);
                for _ in 0..level {
                    self.push_raw("#");
                }
                self.push_raw(" ");
                self.at_line_start = false;
                self.at_block_break = false;
                self.pending_space = false;
            }
            "p" if self.table.is_none() => {
                self.block_break();
                self.p_depth += 1;
                if self.p_depth == 1 && self.summary.is_none() && self.pre_depth == 0 {
                    self.capture_summary = true;
                    self.summary_buf.clear();
                }
            }
            "ul" if self.table.is_none() => {
                if self.lists.is_empty() {
                    self.block_break();
                } else {
                    self.newline();
                }
                self.lists.push(ListKind::Unordered);
            }
            "ol" if self.table.is_none() => {
                if self.lists.is_empty() {
                    self.block_break();
                } else {
                    self.newline();
                }
                self.lists.push(ListKind::Ordered(1));
            }
            "li" if self.table.is_none() => {
                self.newline();
                let indent = self.lists.len().saturating_sub(1) * 2;
                for _ in 0..indent {
                    self.push_raw(" ");
                }
                let prefix = match self.lists.last_mut() {
                    Some(ListKind::Ordered(next)) => {
                        let value = *next;
                        *next += 1;
                        format!("{value}. ")
                    }
                    _ => "- ".to_owned(),
                };
                self.push_raw(&prefix);
                self.at_line_start = false;
                self.at_block_break = false;
                self.pending_space = false;
            }
            "dl" if self.table.is_none() => self.block_break(),
            "dt" if self.table.is_none() => {
                self.block_break();
                self.dt_depth += 1;
                self.push_raw("**");
                self.at_line_start = false;
                self.at_block_break = false;
                self.pending_space = false;
            }
            "dd" if self.table.is_none() => {
                self.newline();
                self.dd_depth += 1;
                self.pending_space = false;
            }
            "blockquote" if self.table.is_none() => {
                self.block_break();
                self.push_raw("> ");
                self.at_line_start = false;
                self.at_block_break = false;
                self.pending_space = false;
            }
            "pre" if self.table.is_none() => {
                self.block_break();
                self.pre_depth += 1;
                if self.pre_depth == 1 {
                    self.pre_buf.clear();
                }
            }
            "code" => {
                if self.pre_depth == 0 {
                    self.code_depth += 1;
                    if self.code_depth == 1 {
                        self.code_buf.clear();
                    }
                }
            }
            "table" if self.table.is_none() => {
                self.block_break();
                self.table = Some(TableState {
                    rows: Vec::new(),
                    current_row: None,
                    current_cell: None,
                });
            }
            "tr" => {
                if let Some(table) = self.table.as_mut() {
                    table.current_row = Some(Vec::new());
                }
            }
            "th" | "td" => {
                if let Some(table) = self.table.as_mut() {
                    table.current_cell = Some(String::new());
                }
            }
            _ => {}
        }
    }

    fn close_tag(&mut self, name: &str) {
        if !self.drop_stack.is_empty() {
            if let Some(pos) = self.drop_stack.iter().rposition(|open| open == name) {
                self.drop_stack.truncate(pos);
            }
            return;
        }
        if self.headerlink_depth > 0 {
            if name == "a" {
                self.headerlink_depth -= 1;
            }
            return;
        }
        let Some(pos) = self.open_stack.iter().rposition(|open| open == name) else {
            return;
        };
        while self.open_stack.len() > pos {
            let popped = self.open_stack.pop().unwrap();
            self.unwind_tag(&popped);
        }
    }

    fn unwind_tag(&mut self, name: &str) {
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if self.heading_level.is_some() => {
                self.heading_level = None;
                self.block_break();
            }
            "p" if self.p_depth > 0 => {
                self.p_depth -= 1;
                if self.p_depth == 0 && self.capture_summary {
                    self.capture_summary = false;
                    let collapsed = collapse_whitespace(&self.summary_buf);
                    if !collapsed.is_empty() {
                        self.summary = Some(truncate_chars(&collapsed, MAX_SUMMARY_CHARS));
                    }
                    self.summary_buf.clear();
                }
                self.block_break();
            }
            "ul" | "ol" if self.table.is_none() => {
                self.lists.pop();
                if self.lists.is_empty() {
                    self.block_break();
                } else {
                    self.newline();
                }
            }
            "li" if self.table.is_none() => self.newline(),
            "dt" if self.dt_depth > 0 => {
                self.dt_depth -= 1;
                self.push_raw("**");
                self.newline();
            }
            "dd" if self.dd_depth > 0 => {
                self.dd_depth -= 1;
                self.block_break();
            }
            "pre" if self.pre_depth > 0 => {
                self.pre_depth -= 1;
                if self.pre_depth == 0 {
                    let raw = std::mem::take(&mut self.pre_buf);
                    let content = raw.trim_matches('\n');
                    self.emit_pre_block(content);
                }
            }
            "code" if self.pre_depth == 0 && self.code_depth > 0 => {
                self.code_depth -= 1;
                if self.code_depth == 0 {
                    let raw = std::mem::take(&mut self.code_buf);
                    let in_table = self
                        .table
                        .as_ref()
                        .is_some_and(|t| t.current_cell.is_some());
                    let span_content = if in_table {
                        raw.replace('|', r"\|")
                    } else {
                        raw.clone()
                    };
                    if let Some(cell) = self.table.as_mut().and_then(|t| t.current_cell.as_mut()) {
                        cell.push_str(&format_code_span(&span_content));
                    } else {
                        self.flush_pending_space();
                        self.emit_code_span(&span_content);
                        self.at_line_start = false;
                        self.at_block_break = false;
                    }
                    if self.capture_summary {
                        self.summary_buf.push_str(&raw);
                    }
                }
            }
            "th" | "td" => {
                if let Some(table) = self.table.as_mut()
                    && let Some(cell) = table.current_cell.take()
                {
                    let cleaned = collapse_whitespace(&cell);
                    if let Some(row) = table.current_row.as_mut() {
                        row.push(cleaned);
                    }
                }
            }
            "tr" => {
                if let Some(table) = self.table.as_mut()
                    && let Some(row) = table.current_row.take()
                    && !row.is_empty()
                {
                    table.rows.push(row);
                }
            }
            "table" => {
                if let Some(table) = self.table.take() {
                    self.emit_table(table);
                }
            }
            _ => {}
        }
    }

    /// Emit a fenced `<pre>` block, always guaranteeing its closing fence fits
    /// within `MAX_REDUCED_BYTES` so subsequent `[Open Manual]` links can never
    /// be swallowed by an unclosed code fence.
    fn emit_pre_block(&mut self, content: &str) {
        if self.truncated {
            return;
        }
        let remaining = MAX_REDUCED_BYTES.saturating_sub(self.out.len());
        // Minimum fence is 3 backticks: "```\n" (4) + "\n```\n" (5) = 9 bytes.
        let initial_fence = backtick_fence(content, 3);
        let open_overhead = initial_fence.len() + 1;
        let close_overhead = 1 + initial_fence.len() + 1;
        if remaining < open_overhead + close_overhead {
            self.truncated = true;
            return;
        }
        let max_body = remaining - open_overhead - close_overhead;
        let body = if content.len() <= max_body {
            content
        } else {
            self.truncated = true;
            let mut end = max_body;
            while end > 0 && !content.is_char_boundary(end) {
                end -= 1;
            }
            &content[..end]
        };
        let fence = backtick_fence(body, 3);
        self.out.push_str(&fence);
        self.out.push('\n');
        self.out.push_str(body);
        if !body.is_empty() && !body.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push_str(&fence);
        self.out.push('\n');
        self.at_line_start = true;
        self.at_block_break = false;
        if !self.truncated {
            self.block_break();
        }
    }

    /// Emit an inline `<code>` span, reserving space for balanced backtick
    /// delimiters (and optional space padding) inside `MAX_REDUCED_BYTES`.
    fn emit_code_span(&mut self, content: &str) {
        if self.truncated {
            return;
        }
        let sanitized = collapse_line_breaks(content);
        let remaining = MAX_REDUCED_BYTES.saturating_sub(self.out.len());
        // Always budget for matching delimiters and single-space padding on both sides.
        let initial_fence = backtick_fence(&sanitized, 1);
        let overhead = (initial_fence.len() + 1) * 2;
        if remaining <= overhead {
            self.truncated = true;
            return;
        }
        let max_body = remaining - overhead;
        let body = if sanitized.len() <= max_body {
            sanitized.as_str()
        } else {
            self.truncated = true;
            let mut end = max_body;
            while end > 0 && !sanitized.is_char_boundary(end) {
                end -= 1;
            }
            &sanitized[..end]
        };
        let span = format_code_span(body);
        debug_assert!(span.len() <= remaining);
        self.out.push_str(&span);
    }

    fn flush_code_if_needed(&mut self) {
        if self.code_depth > 0 {
            self.code_depth = 0;
            let raw = std::mem::take(&mut self.code_buf);
            self.emit_code_span(&raw);
        }
    }

    fn emit_table(&mut self, table: TableState) {
        if table.rows.is_empty() || self.truncated {
            return;
        }
        let cols = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        for (row_idx, row) in table.rows.iter().enumerate() {
            let mut line = String::new();
            line.push('|');
            for col in 0..cols {
                line.push(' ');
                if let Some(cell) = row.get(col) {
                    line.push_str(cell);
                }
                line.push_str(" |");
            }
            line.push('\n');
            if row_idx == 0 {
                line.push('|');
                for _ in 0..cols {
                    line.push_str(" --- |");
                }
                line.push('\n');
            }
            if line.len() > MAX_REDUCED_BYTES.saturating_sub(self.out.len()) {
                self.truncated = true;
                return;
            }
            self.out.push_str(&line);
            self.at_line_start = true;
            self.at_block_break = false;
        }
        self.block_break();
    }

    fn emit_text(&mut self, raw: &str) {
        if self.dropping() || self.truncated {
            return;
        }
        let decoded = decode_entities(raw);
        if self.pre_depth > 0 {
            if self.pre_buf.len() < MAX_REDUCED_BYTES.saturating_add(1024) {
                self.pre_buf.push_str(&decoded);
            }
            return;
        }
        if self.code_depth > 0 {
            if self.code_buf.len() < MAX_REDUCED_BYTES.saturating_add(1024) {
                self.code_buf.push_str(&decoded);
            }
            return;
        }
        if let Some(cell) = self.table.as_mut().and_then(|t| t.current_cell.as_mut()) {
            let collapsed = collapse_whitespace_keep_edges(&decoded);
            cell.push_str(&escape_markdown(&collapsed));
            return;
        }
        let mut saw_space = false;
        let mut out_chunk = String::new();
        for ch in decoded.chars() {
            if ch.is_whitespace() {
                if !self.at_line_start {
                    saw_space = true;
                }
                if self.capture_summary {
                    self.summary_buf.push(' ');
                }
            } else {
                if saw_space || self.pending_space {
                    if !self.at_line_start {
                        out_chunk.push(' ');
                    }
                    saw_space = false;
                    self.pending_space = false;
                }
                if self.capture_summary {
                    self.summary_buf.push(ch);
                }
                push_escaped_char(&mut out_chunk, ch);
                self.at_line_start = false;
                self.at_block_break = false;
            }
        }
        if saw_space && !self.at_line_start {
            self.pending_space = true;
        }
        self.push_raw(&out_chunk);
    }

    fn flush_pending_space(&mut self) {
        if self.pending_space && !self.at_line_start {
            self.push_raw(" ");
        }
        self.pending_space = false;
    }

    fn newline(&mut self) {
        self.pending_space = false;
        if !self.at_line_start {
            self.push_raw("\n");
            self.at_line_start = true;
        }
    }

    fn block_break(&mut self) {
        self.pending_space = false;
        if self.out.is_empty() || self.at_block_break {
            return;
        }
        if !self.at_line_start {
            self.push_raw("\n\n");
        } else if !self.out.ends_with("\n\n") {
            self.push_raw("\n");
        }
        self.at_line_start = true;
        self.at_block_break = true;
    }

    fn push_raw(&mut self, text: &str) {
        if self.truncated || text.is_empty() {
            return;
        }
        let remaining = MAX_REDUCED_BYTES.saturating_sub(self.out.len());
        if remaining == 0 {
            self.truncated = true;
            return;
        }
        if text.len() <= remaining {
            self.out.push_str(text);
        } else {
            let mut end = remaining;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            self.out.push_str(&text[..end]);
            self.truncated = true;
        }
    }

    fn finish(mut self) -> Result<ManualPage, ManualError> {
        while let Some(popped) = self.open_stack.pop() {
            self.unwind_tag(&popped);
        }
        let markdown = self.out.trim().to_owned();
        if markdown.is_empty() {
            return Err(ManualError::MissingArticle);
        }
        Ok(ManualPage {
            markdown,
            summary: self.summary,
        })
    }
}

#[cfg(test)]
pub(crate) fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        push_escaped_char(&mut out, ch);
    }
    out
}

#[cfg(not(test))]
fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        push_escaped_char(&mut out, ch);
    }
    out
}

fn push_escaped_char(out: &mut String, ch: char) {
    if matches!(
        ch,
        '\\' | '['
            | ']'
            | '('
            | ')'
            | '*'
            | '_'
            | '`'
            | '<'
            | '>'
            | '#'
            | '!'
            | '~'
            | '|'
            | ':'
            | '.'
            | '-'
            | '+'
            | '='
            | '$'
            | '&'
    ) {
        out.push('\\');
    }
    out.push(ch);
}

fn backtick_fence(content: &str, min_len: usize) -> String {
    let max_run = longest_backtick_run(content);
    "`".repeat((max_run + 1).max(min_len))
}

fn collapse_line_breaks(text: &str) -> String {
    if text.contains(['\r', '\n']) {
        text.replace(['\r', '\n'], " ")
    } else {
        text.to_owned()
    }
}

fn format_code_span(content: &str) -> String {
    let sanitized = collapse_line_breaks(content);
    let fence = backtick_fence(&sanitized, 1);
    let needs_pad = sanitized.starts_with('`')
        || sanitized.ends_with('`')
        || (sanitized.starts_with(' ')
            && sanitized.ends_with(' ')
            && sanitized.chars().any(|c| c != ' '));
    if needs_pad {
        format!("{fence} {sanitized} {fence}")
    } else {
        format!("{fence}{sanitized}{fence}")
    }
}

fn longest_backtick_run(text: &str) -> usize {
    let mut best = 0;
    let mut cur = 0;
    for b in text.bytes() {
        if b == b'`' {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn collapse_whitespace_keep_edges(text: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            pending = true;
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(ch);
        }
    }
    if pending {
        out.push(' ');
    }
    out
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return out;
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return filter_control_chars(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&filter_control_chars(&rest[..amp]));
        let after = &rest[amp + 1..];
        let Some(semi) = after
            .as_bytes()
            .iter()
            .take(MAX_ENTITY_SCAN_BYTES)
            .position(|&b| b == b';')
            .filter(|&i| i > 0)
        else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        if let Some(decoded) = decode_one_entity(entity) {
            for ch in decoded.chars() {
                if allowed_char(ch) {
                    out.push(ch);
                }
            }
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(&filter_control_chars(rest));
    out
}

fn decode_one_entity(entity: &str) -> Option<String> {
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    if let Some(dec) = entity.strip_prefix('#') {
        let code = dec.parse::<u32>().ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    let s = match entity {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "hellip" => "…",
        "times" => "×",
        "minus" => "−",
        "plusmn" => "±",
        "deg" => "°",
        _ => return None,
    };
    Some(s.to_owned())
}

fn allowed_char(ch: char) -> bool {
    ch == '\n' || ch == '\t' || !ch.is_control()
}

fn filter_control_chars(text: &str) -> String {
    if text.chars().all(allowed_char) {
        text.to_owned()
    } else {
        text.chars().filter(|&c| allowed_char(c)).collect()
    }
}
