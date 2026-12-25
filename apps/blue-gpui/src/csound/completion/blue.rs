use super::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Documentation, LspRange, TextEdit,
    markdown_content,
};
use crate::csound::manual_help;

pub(super) struct Entry {
    pub(super) name: &'static str,
    syntax: &'static str,
    summary: &'static str,
}

static INSTRUMENT: [Entry; 4] = [
    Entry {
        name: "<INSTR_ID>",
        syntax: "",
        summary: "The instrument identifier formatted for Csound. A named instrument is quoted.",
    },
    Entry {
        name: "<INSTR_NAME>",
        syntax: "",
        summary: "The author’s instrument identifier without added quotes.",
    },
    Entry {
        name: "blueMixerIn",
        syntax: "a1 [, a2, ...] blueMixerIn",
        summary: "Read the audio signals from the current instrument’s mixer channel.",
    },
    Entry {
        name: "blueMixerOut",
        syntax: "blueMixerOut a1 [, a2, ...]\nblueMixerOut \"subchannel\", a1 [, a2, ...]",
        summary: "Send audio signals to the current instrument’s mixer channel or to a named subchannel.",
    },
];

static SCORE: [Entry; 4] = [
    Entry {
        name: "<TOTAL_DUR>",
        syntax: "",
        summary: "The duration passed to Blue’s global score generator.",
    },
    Entry {
        name: "<RENDER_START>",
        syntax: "",
        summary: "The render start in score time.",
    },
    Entry {
        name: "<RENDER_START_ABSOLUTE>",
        syntax: "",
        summary: "The render start in seconds after conversion using the tempo map.",
    },
    Entry {
        name: "<PROCESSING_START>",
        syntax: "",
        summary: "The render start in score time, under the older replacement name.",
    },
];

pub(super) fn entries(score: bool) -> impl Iterator<Item = &'static Entry> {
    if score {
        SCORE.iter()
    } else {
        INSTRUMENT.iter()
    }
}

impl Entry {
    pub(super) fn help(&self) -> String {
        let head = if self.syntax.is_empty() {
            manual_help::inline_code(self.name)
        } else {
            let body = self.syntax;
            let fence = "`".repeat(3);
            format!("{fence}\n{body}\n{fence}")
        };
        format!("{head}\n\n{}", manual_help::escape_markdown(self.summary))
    }

    pub(super) fn item(&self, range: LspRange) -> CompletionItem {
        let (kind, detail) = if self.syntax.is_empty() {
            (CompletionItemKind::CONSTANT, "Blue variable")
        } else {
            (CompletionItemKind::FUNCTION, "Blue opcode")
        };
        CompletionItem {
            label: self.name.into(),
            kind: Some(kind),
            detail: Some(detail.into()),
            documentation: Some(Documentation::MarkupContent(markdown_content(self.help()))),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: self.name.into(),
            })),
            ..Default::default()
        }
    }
}
