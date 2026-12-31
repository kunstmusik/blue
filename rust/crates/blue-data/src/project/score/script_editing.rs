//! Authored script identity and defaults. The host owns execution policy.
use super::Content;
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScoreScriptLanguage {
    Python,
    JavaScript,
    Clojure,
}

impl ScoreScriptLanguage {
    pub(super) fn from_type(kind: &str) -> Option<Self> {
        match kind {
            "PythonObject" | "blue.soundObject.PythonObject" => Some(Self::Python),
            "JavaScriptObject" | "blue.soundObject.JavaScriptObject" => Some(Self::JavaScript),
            "ClojureObject" | "blue.clojure.soundObject.ClojureObject" => Some(Self::Clojure),
            _ => None,
        }
    }

    pub(super) fn field(self) -> &'static str {
        match self {
            Self::Python => "pythonCode",
            Self::JavaScript => "javaScriptCode",
            Self::Clojure => "clojureCode",
        }
    }

    pub(super) fn default_source(self) -> &'static str {
        match self {
            Self::Python => r#"score = "i1 0 2 3 4 5""#,
            Self::JavaScript => r#"score = "i1 0 2 3 4 5";"#,
            Self::Clojure => {
                ";use symbol blueDuration for duration from blue\n(def score \"i1 0 2 3 4 5\")"
            }
        }
    }

    pub(super) fn content(self, code: String, on_load: bool) -> Content {
        let kind = match self {
            Self::Python => "blue.soundObject.PythonObject",
            Self::JavaScript => "blue.soundObject.JavaScriptObject",
            Self::Clojure => "blue.clojure.soundObject.ClojureObject",
        };
        Content::Script {
            kind,
            field: self.field(),
            code,
            on_load,
        }
    }

    pub(super) fn authored(self) -> Content {
        self.content(self.default_source().into(), false)
    }
}
