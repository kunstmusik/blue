use super::{Summary, http::Response};
use serde::Deserialize;
use serde_json::{Map, Value, json};

const TOOL: &str = "get_project_summary";
const VERSION: &str = "2025-11-25";
const SUMMARY_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 192 * 1024;

pub(super) enum Action {
    Respond(Response),
    GetProjectSummary(Value),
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
        "tools/call" if is_summary_call(&message.params) => return Action::GetProjectSummary(id),
        "ping" | "tools/list" | "tools/call" => None,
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
            "name": TOOL,
            "description": "Read the active Blue project's committed summary.",
            "inputSchema": {"type": "object", "additionalProperties": false},
            "annotations": {"readOnlyHint": true}
        }]
    })
}

fn only_metadata(params: &Map<String, Value>) -> bool {
    params
        .iter()
        .all(|(key, value)| key == "_meta" && value.is_object())
}

fn is_summary_call(params: &Map<String, Value>) -> bool {
    params.get("name").and_then(Value::as_str) == Some(TOOL)
        && params.iter().all(|(key, value)| match key.as_str() {
            "name" => true,
            "_meta" => value.is_object(),
            "arguments" => value.as_object().is_some_and(Map::is_empty),
            _ => false,
        })
}

pub(super) fn summary_response(id: Value, summary: Summary) -> Response {
    let result = match summary {
        Ok(data) => {
            let text = data.to_string();
            if text.len() <= SUMMARY_LIMIT {
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": data
                })
            } else {
                tool_error("The project summary exceeds the response limit.")
            }
        }
        Err(message) if message.len() <= SUMMARY_LIMIT => tool_error(&message),
        Err(_) => tool_error("The project summary is unavailable."),
    };
    let response = result_bytes(&id, result);
    if response.len() > RESPONSE_LIMIT {
        return result_response(
            &id,
            tool_error("The project summary exceeds the response limit."),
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
