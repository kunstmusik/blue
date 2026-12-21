use super::{InspectionResult, http::Response};
use serde::Deserialize;
use serde_json::{Map, Value, json};

const SUMMARY: &str = "get_project_summary";
const LIST: &str = "list_score_objects";
const MAX_PATH_ELEMENT: usize = 10_000;
const MAX_PATH_LEN: usize = 32;
const MAX_PAGE: usize = 500;
const DEFAULT_PAGE: usize = 100;
const MAX_OFFSET: u64 = 9_007_199_254_740_991;
const VERSION: &str = "2025-11-25";
const SUMMARY_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 192 * 1024;

pub(super) enum Action {
    Respond(Response),
    Inspect { id: Value, query: Query },
}

#[derive(Debug, PartialEq)]
pub enum Query {
    ProjectSummary,
    ScoreObjects(ScoreObjectsQuery),
}

impl Query {
    pub(super) fn subject(&self) -> &'static str {
        match self {
            Self::ProjectSummary => "project summary",
            Self::ScoreObjects(_) => "score object list",
        }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreLayerLocator {
    pub layer_group_path: Vec<usize>,
    pub layer_index: usize,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreObjectsQuery {
    pub layer: ScoreLayerLocator,
    #[serde(default, deserialize_with = "present")]
    pub start: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    pub end: Option<f64>,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_page")]
    pub limit: usize,
}

const fn default_page() -> usize {
    DEFAULT_PAGE
}

fn present<'de, D, V>(deserializer: D) -> Result<Option<V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    V::deserialize(deserializer).map(Some)
}

impl ScoreObjectsQuery {
    fn valid(&self) -> bool {
        let path = &self.layer.layer_group_path;
        path.len() <= MAX_PATH_LEN
            && path.len() % 2 == 1
            && path.iter().all(|&index| index <= MAX_PATH_ELEMENT)
            && self.layer.layer_index <= MAX_PATH_ELEMENT
            && self.offset as u64 <= MAX_OFFSET
            && (1..=MAX_PAGE).contains(&self.limit)
            && match (self.start, self.end) {
                (None, None) => true,
                (Some(start), Some(end)) => {
                    start.is_finite() && end.is_finite() && start >= 0. && start < end
                }
                _ => false,
            }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    jsonrpc: String,
    #[serde(default)]
    id: Id,
    method: String,
    #[serde(default)]
    params: Map<String, Value>,
}

#[derive(Default, Deserialize)]
#[serde(untagged)]
enum Id {
    Text(String),
    Signed(i64),
    Unsigned(u64),
    #[default]
    #[serde(skip)]
    Missing,
}

impl Id {
    fn into_value(self) -> Option<Value> {
        match self {
            Self::Text(value) => Some(value.into()),
            Self::Signed(value) => Some(value.into()),
            Self::Unsigned(value) => Some(value.into()),
            Self::Missing => None,
        }
    }
}

pub(super) fn supports_version(version: &[u8]) -> bool {
    version == VERSION.as_bytes() || matches!(version, b"2025-06-18" | b"2025-03-26")
}

pub(super) fn dispatch(body: &[u8]) -> Action {
    let message: Message = match serde_json::from_slice(body) {
        Ok(message) => message,
        Err(error) if error.is_syntax() || error.is_eof() => {
            return Action::Respond(error_response(Value::Null, -32700, "Parse error"));
        }
        Err(_) => {
            return Action::Respond(error_response(Value::Null, -32600, "Invalid request"));
        }
    };
    let id = message.id.into_value();
    if message.jsonrpc != "2.0" {
        return Action::Respond(error_response(Value::Null, -32600, "Invalid request"));
    }
    let Some(id) = id else {
        let response =
            if message.method == "notifications/initialized" && only_metadata(&message.params) {
                Response::empty("202 Accepted")
            } else {
                Response::empty("400 Bad Request")
            };
        return Action::Respond(response);
    };

    let result = match message.method.as_str() {
        "initialize" => initialize(&message.params),
        "ping" if only_metadata(&message.params) => Some(json!({})),
        "tools/list" if only_metadata(&message.params) => Some(tools()),
        "tools/call" => {
            if let Some(query) = tool_call(message.params) {
                return Action::Inspect { id, query };
            }
            None
        }
        "ping" | "tools/list" => None,
        _ => return Action::Respond(error_response(id, -32601, "Method not found")),
    };
    Action::Respond(match result {
        Some(result) => result_response(&id, result),
        None => error_response(id, -32602, "Invalid parameters"),
    })
}

fn initialize(params: &Map<String, Value>) -> Option<Value> {
    let version = params.get("protocolVersion")?.as_str()?;
    params.get("capabilities")?.as_object()?;
    let client = params.get("clientInfo")?.as_object()?;
    client.get("name")?.as_str()?;
    client.get("version")?.as_str()?;
    let version = if supports_version(version.as_bytes()) {
        version
    } else {
        VERSION
    };
    Some(json!({
        "protocolVersion": version,
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "blue-gpui", "version": env!("CARGO_PKG_VERSION")}
    }))
}

fn tools() -> Value {
    json!({
        "tools": [{
            "name": SUMMARY,
            "description": "Read the active Blue project's committed summary.",
            "inputSchema": {"type": "object", "additionalProperties": false},
            "annotations": {"readOnlyHint": true}
        }, {
            "name": LIST,
            "title": "List Score Objects",
            "description": "List committed placement metadata on one score layer, with an optional half-open beat range and paging.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["layer"],
                "properties": {
                    "layer": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["layerGroupPath", "layerIndex"],
                        "properties": {
                            "layerGroupPath": {
                                "type": "array", "minItems": 1, "maxItems": MAX_PATH_LEN,
                                "description": "Odd-length path from the project summary.",
                                "items": {"type": "integer", "minimum": 0, "maximum": MAX_PATH_ELEMENT}
                            },
                            "layerIndex": {"type": "integer", "minimum": 0, "maximum": MAX_PATH_ELEMENT}
                        }
                    },
                    "start": {"type": "number", "minimum": 0},
                    "end": {"type": "number", "exclusiveMinimum": 0},
                    "offset": {"type": "integer", "minimum": 0, "maximum": MAX_OFFSET},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_PAGE, "default": DEFAULT_PAGE}
                }
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }]
    })
}

fn only_metadata(params: &Map<String, Value>) -> bool {
    params
        .iter()
        .all(|(key, value)| key == "_meta" && value.is_object())
}

fn tool_call(mut params: Map<String, Value>) -> Option<Query> {
    let name = params.remove("name")?;
    let arguments = params.remove("arguments");
    if !only_metadata(&params) {
        return None;
    }
    match name.as_str()? {
        SUMMARY
            if arguments
                .as_ref()
                .is_none_or(|v| v.as_object().is_some_and(Map::is_empty)) =>
        {
            Some(Query::ProjectSummary)
        }
        LIST => {
            let arguments = arguments?;
            // Serde also accepts positional sequences for structs. Both wire
            // records are named objects in the Electron and MCP schemas.
            arguments.as_object()?.get("layer")?.as_object()?;
            let query: ScoreObjectsQuery = serde_json::from_value(arguments).ok()?;
            query.valid().then_some(Query::ScoreObjects(query))
        }
        _ => None,
    }
}

pub(super) fn inspection_response(id: Value, subject: &str, summary: InspectionResult) -> Response {
    let result = match summary {
        Ok(data) => {
            let text = data.to_string();
            if text.len() <= SUMMARY_LIMIT {
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": data
                })
            } else {
                tool_error(&format!("The {subject} exceeds the response limit."))
            }
        }
        Err(message) if message.len() <= SUMMARY_LIMIT => tool_error(&message),
        Err(_) => tool_error(&format!("The {subject} is unavailable.")),
    };
    let response = result_bytes(&id, result);
    if response.len() > RESPONSE_LIMIT {
        return result_response(
            &id,
            tool_error(&format!("The {subject} exceeds the response limit.")),
        );
    }
    Response::json("200 OK", response)
}

fn tool_error(message: &str) -> Value {
    json!({"isError": true, "content": [{"type": "text", "text": message}]})
}

fn result_bytes(id: &Value, result: Value) -> Vec<u8> {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
        .to_string()
        .into_bytes()
}

fn result_response(id: &Value, result: Value) -> Response {
    Response::json("200 OK", result_bytes(id, result))
}

fn error_response(id: Value, code: i32, message: &str) -> Response {
    let body = json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
    Response::json("200 OK", body.to_string().into_bytes())
}
