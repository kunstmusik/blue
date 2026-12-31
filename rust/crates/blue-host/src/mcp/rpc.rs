use super::{Failure, InspectionResult, edit, http::Response};
use serde::Deserialize;
use serde_json::{Map, Value, json};

const SUMMARY: &str = "get_project_summary";
const INSTRUMENT: &str = "get_instrument";
const LIST: &str = "list_score_objects";
const CSD: &str = "generate_csd";
const MAX_INSTRUMENT_ID: usize = 200;
const SCHEMA: &str = "https://json-schema.org/draft/2020-12/schema";
const MAX_PATH_ELEMENT: usize = 10_000;
const MAX_PATH_LEN: usize = 32;
const MAX_PAGE: usize = 500;
const DEFAULT_PAGE: usize = 100;
const MAX_OFFSET: u64 = 9_007_199_254_740_991;
const VERSION: &str = "2025-11-25";

/// URI, name, title, description and MIME type, as Electron lists them.
const RESOURCES: [[&str; 5]; 4] = [
    [
        "blue://project/summary",
        "project-summary",
        "Blue Project Summary",
        "Live project metadata, receipt, file path, dirty state, instruments, and sound layers.",
        "application/json",
    ],
    [
        "blue://project/csd",
        "project-csd",
        "Blue Project Disk-Profile CSD",
        "Observation-only disk-profile Csound CSD generated for the current project receipt.",
        "text/plain",
    ],
    [
        "blue://project/instruments",
        "project-instruments",
        "Blue Project Instruments",
        "Assignment IDs, names, instrument types, and enabled state.",
        "application/json",
    ],
    [
        "blue://engine/status",
        "engine-status",
        "Blue Engine Status",
        "Csound engine connection, playback state, active document ID, and bounded console tail.",
        "application/json",
    ],
];

pub(super) enum Action {
    Respond(Response),
    Inspect { id: Value, query: Query, form: Form },
}

/// Whether the client asked with a tool or read a resource.
pub(super) enum Form {
    Tool,
    Resource(&'static str),
}

#[derive(Debug, PartialEq)]
pub enum Query {
    ProjectSummary,
    Instruments,
    Instrument(String),
    ScoreObjects(ScoreObjectsQuery),
    Csd,
    EngineStatus,
    /// Needs the user's permission.
    Change(edit::Change),
}

impl Query {
    pub(super) fn subject(&self) -> &'static str {
        match self {
            Self::ProjectSummary => "project summary",
            Self::Instruments => "instrument list",
            Self::Instrument(_) => "instrument",
            Self::ScoreObjects(_) => "score object list",
            Self::Csd => "generated CSD",
            Self::EngineStatus => "engine status",
            Self::Change(_) => "requested change",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreLayerLocator {
    pub layer_group_path: Vec<usize>,
    pub layer_index: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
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
        "initialize" => {
            return Action::Respond(match initialize(&message.params) {
                Some((result, client)) => result_response(&id, result).naming(&client),
                None => invalid_parameters(id),
            });
        }
        "ping" if only_metadata(&message.params) => Some(json!({})),
        "tools/list" if only_metadata(&message.params) => Some(tools()),
        "resources/list" if only_metadata(&message.params) => Some(resources()),
        "resources/templates/list" if only_metadata(&message.params) => {
            Some(json!({"resourceTemplates": []}))
        }
        "tools/call" => return tool_call(id, message.params),
        "resources/read" => return resource_read(id, message.params),
        "ping" | "tools/list" | "resources/list" | "resources/templates/list" => None,
        _ => return Action::Respond(error_response(id, -32601, "Method not found")),
    };
    Action::Respond(match result {
        Some(result) => result_response(&id, result),
        None => invalid_parameters(id),
    })
}

fn invalid_parameters(id: Value) -> Response {
    error_response(id, -32602, "Invalid parameters")
}

/// The result and the client's name.
fn initialize(params: &Map<String, Value>) -> Option<(Value, String)> {
    let version = params.get("protocolVersion")?.as_str()?;
    params.get("capabilities")?.as_object()?;
    let client = params.get("clientInfo")?.as_object()?;
    let name = client.get("name")?.as_str()?;
    client.get("version")?.as_str()?;
    let version = if supports_version(version.as_bytes()) {
        version
    } else {
        VERSION
    };
    let result = json!({
        "protocolVersion": version,
        "capabilities": {"resources": {}, "tools": {}},
        "serverInfo": {"name": "Blue", "version": env!("CARGO_PKG_VERSION")}
    });
    Some((result, name.to_owned()))
}

fn tool(name: &str, title: &str, description: &str, mut schema: Value) -> Value {
    schema["$schema"] = SCHEMA.into();
    schema["type"] = "object".into();
    schema["additionalProperties"] = false.into();
    json!({
        "name": name, "title": title, "description": description, "inputSchema": schema,
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
    })
}

/// The tools that need the user's permission.
fn changing_tools() -> [Value; 7] {
    let object = |required: &[&str], properties: Value| {
        let mut schema =
            json!({"type": "object", "additionalProperties": false, "properties": properties});
        if !required.is_empty() {
            schema["required"] = required.into();
        }
        schema
    };
    let text = |max: usize| json!({"type": "string", "minLength": 1, "maxLength": max});
    let string = json!({"type": "string"});
    let index = |max: usize| json!({"type": "integer", "minimum": 0, "maximum": max});
    let receipt = object(
        &["documentId", "revision", "stateId"],
        json!({
            "documentId": text(512),
            "revision": {"type": "integer", "minimum": 0, "maximum": MAX_OFFSET},
            "stateId": text(512)
        }),
    );
    let changing =
        |name, title, description, idempotent: bool, required: &[&str], mut properties: Value| {
            properties["expected"] = receipt.clone();
            let mut value = tool(
                name,
                title,
                description,
                json!({"properties": properties, "required": required}),
            );
            // Render publishes a new file without replacing an existing one.
            let destructive = matches!(
                name,
                edit::UPDATE_CODE | edit::UPSERT | edit::UPDATE_OBJECT | edit::SET_PROPERTIES
            );
            value["annotations"] = json!({
                "readOnlyHint": false, "destructiveHint": destructive, "idempotentHint": idempotent
            });
            value
        };
    [
        changing(
            edit::UPDATE_CODE,
            "Update Instrument Code",
            "Update code fields on an existing GenericInstrument or BlueSynthBuilder instrument in the Arrangement.",
            true,
            &["expected", "instrumentId", "changes"],
            json!({
                "instrumentId": text(MAX_INSTRUMENT_ID),
                "changes": object(&[], json!({
                    "text": string, "instrumentText": string, "alwaysOnInstrumentText": string,
                    "globalOrc": string, "globalSco": string
                }))
            }),
        ),
        changing(
            edit::UPSERT,
            "Upsert Instrument",
            "Update metadata/enabled state of an existing Arrangement instrument, or create a new GenericInstrument with the given ID and name.",
            true,
            &["expected", "instrumentId", "changes"],
            json!({
                "instrumentId": text(MAX_INSTRUMENT_ID),
                "changes": object(&[], json!({
                    "name": text(MAX_INSTRUMENT_ID), "enabled": {"type": "boolean"}
                }))
            }),
        ),
        changing(
            edit::UPDATE_OBJECT,
            "Update Score Object",
            "Update timing and/or GenericScore text on an existing timeline score object identified by its layer locator and objectIndex.",
            true,
            &["expected", "locator", "changes"],
            json!({
                "locator": object(&["layerGroupPath", "layerIndex", "objectIndex"], json!({
                    "layerGroupPath": {
                        "type": "array", "minItems": 1, "maxItems": MAX_PATH_LEN,
                        "items": index(MAX_PATH_ELEMENT)
                    },
                    "layerIndex": index(MAX_PATH_ELEMENT),
                    "objectIndex": index(100_000)
                })),
                "changes": object(&[], json!({
                    "start": {"type": "number", "minimum": 0},
                    "duration": {"type": "number", "exclusiveMinimum": 0},
                    "name": {"type": "string", "maxLength": 1000},
                    "text": string
                }))
            }),
        ),
        changing(
            edit::SET_PROPERTIES,
            "Set Project Properties",
            "Update realtime project metadata or audio properties (title, author, notes, sampleRate, ksmps, nchnls) without modifying disk render settings.",
            true,
            &["expected", "changes"],
            json!({
                "changes": object(&[], json!({
                    "title": {"type": "string", "maxLength": 1000},
                    "author": {"type": "string", "maxLength": 1000},
                    "notes": {"type": "string", "maxLength": 200_000},
                    "sampleRate": {"type": "integer", "minimum": 1, "maximum": MAX_OFFSET},
                    "ksmps": {"type": "integer", "minimum": 1, "maximum": 0x7fff_ffff},
                    "nchnls": {"type": "integer", "minimum": 1, "maximum": 256}
                }))
            }),
        ),
        changing(
            edit::PLAY,
            "Transport Play",
            "Request local confirmation and start timeline playback for the active project receipt.",
            true,
            &["expected"],
            json!({}),
        ),
        changing(
            edit::STOP,
            "Transport Stop",
            "Stop active timeline playback for the matching active project receipt.",
            true,
            &["expected"],
            json!({}),
        ),
        changing(
            edit::RENDER,
            "Render to Disk",
            "Request local confirmation and render the active eligible project to a new single-leaf WAV file in the project directory or a chosen folder.",
            false,
            &["expected", "filename"],
            json!({
                "filename": text(255),
                "destination": {"type": "string", "enum": ["project", "choose"]}
            }),
        ),
    ]
}

fn tools() -> Value {
    let index = json!({"type": "integer", "minimum": 0, "maximum": MAX_PATH_ELEMENT});
    let mut tools = json!([
        tool(
            SUMMARY,
            "Get Project Summary",
            "Return the active project receipt, metadata, file path, dirty state, instruments, and sound layers.",
            json!({"properties": {}}),
        ),
        tool(
            INSTRUMENT,
            "Get Instrument",
            "Return metadata and supported code fields for an arrangement instrument by ID.",
            json!({
                "properties": {
                    "instrumentId": {"type": "string", "minLength": 1, "maxLength": MAX_INSTRUMENT_ID}
                },
                "required": ["instrumentId"]
            }),
        ),
        tool(
            LIST,
            "List Score Objects",
            "List ordered score objects on a layer, optionally filtered by a half-open [start, end) beat range and paginated.",
            json!({
                "properties": {
                    "layer": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["layerGroupPath", "layerIndex"],
                        "properties": {
                            "layerGroupPath": {
                                "type": "array", "minItems": 1, "maxItems": MAX_PATH_LEN,
                                "items": index
                            },
                            "layerIndex": index
                        }
                    },
                    "start": {"type": "number", "minimum": 0},
                    "end": {"type": "number", "exclusiveMinimum": 0},
                    "offset": {"type": "integer", "minimum": 0, "maximum": MAX_OFFSET},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_PAGE}
                },
                "required": ["layer"]
            }),
        ),
        tool(
            CSD,
            "Generate Observation-Only CSD",
            "Generate a disk-profile CSD for the active project when observation-only generation is eligible.",
            json!({"properties": {}}),
        ),
    ]);
    if let Some(list) = tools.as_array_mut() {
        list.extend(changing_tools());
    }
    json!({"tools": tools})
}

fn resources() -> Value {
    let resources = RESOURCES.map(|[uri, name, title, description, mime]| {
        json!({
            "uri": uri, "name": name, "title": title,
            "description": description, "mimeType": mime
        })
    });
    json!({"resources": resources})
}

fn resource_read(id: Value, params: Map<String, Value>) -> Action {
    let uri = params.get("uri").and_then(Value::as_str);
    let extra = params
        .iter()
        .any(|(key, value)| key != "uri" && !(key == "_meta" && value.is_object()));
    let Some(uri) = uri.filter(|_| !extra) else {
        return Action::Respond(invalid_parameters(id));
    };
    let (uri, query) = match RESOURCES.iter().position(|resource| resource[0] == uri) {
        Some(0) => (RESOURCES[0][0], Query::ProjectSummary),
        Some(1) => (RESOURCES[1][0], Query::Csd),
        Some(2) => (RESOURCES[2][0], Query::Instruments),
        Some(3) => (RESOURCES[3][0], Query::EngineStatus),
        _ => {
            return Action::Respond(error_with_data(
                id,
                -32602,
                &format!("Resource not found: {uri}"),
                json!({"uri": uri}),
            ));
        }
    };
    Action::Inspect {
        id,
        query,
        form: Form::Resource(uri),
    }
}

fn only_metadata(params: &Map<String, Value>) -> bool {
    params
        .iter()
        .all(|(key, value)| key == "_meta" && value.is_object())
}

fn tool_call(id: Value, mut params: Map<String, Value>) -> Action {
    let name = params.remove("name");
    let arguments = params.remove("arguments");
    let Some(name) = name
        .as_ref()
        .and_then(Value::as_str)
        .filter(|_| only_metadata(&params))
    else {
        return Action::Respond(invalid_parameters(id));
    };
    let none = arguments
        .as_ref()
        .is_none_or(|v| v.as_object().is_some_and(Map::is_empty));
    let query = match name {
        SUMMARY => none.then_some(Query::ProjectSummary),
        CSD => none.then_some(Query::Csd),
        INSTRUMENT => arguments.and_then(instrument_arguments),
        LIST => arguments.and_then(score_arguments),
        edit::UPDATE_CODE
        | edit::UPSERT
        | edit::UPDATE_OBJECT
        | edit::SET_PROPERTIES
        | edit::PLAY
        | edit::STOP
        | edit::RENDER => arguments
            .and_then(|arguments| edit::parse(name, arguments))
            .map(Query::Change),
        _ => {
            let message = format!("Tool {name} not found");
            return Action::Respond(error_response(id, -32602, &message));
        }
    };
    match query {
        Some(query) => Action::Inspect {
            id,
            query,
            form: Form::Tool,
        },
        // Electron reports bad arguments as a tool error that the model reads.
        None => {
            let message = format!("Input validation error: Invalid arguments for tool {name}");
            let result = json!({"isError": true, "content": [{"type": "text", "text": message}]});
            Action::Respond(result_response(&id, result))
        }
    }
}

fn instrument_arguments(arguments: Value) -> Option<Query> {
    let arguments = arguments.as_object()?;
    let id = arguments.get("instrumentId")?.as_str()?;
    (arguments.len() == 1 && !id.trim().is_empty() && id.chars().count() <= MAX_INSTRUMENT_ID)
        .then(|| Query::Instrument(id.to_owned()))
}

fn score_arguments(arguments: Value) -> Option<Query> {
    // Serde also accepts positional sequences for structs. Both wire records
    // are named objects in the Electron and MCP schemas.
    arguments.as_object()?.get("layer")?.as_object()?;
    let query: ScoreObjectsQuery = serde_json::from_value(arguments).ok()?;
    query.valid().then_some(Query::ScoreObjects(query))
}

pub(super) fn inspection_response(id: Value, form: Form, result: InspectionResult) -> Response {
    let result = match (form, result) {
        (Form::Tool, Ok(data)) => json!({
            "content": [{"type": "text", "text": data.to_string()}],
            "structuredContent": data
        }),
        (Form::Tool, Err(failure)) => {
            let data = failure_data(&failure);
            json!({
                "isError": true,
                "content": [{"type": "text", "text": data.to_string()}],
                "structuredContent": data
            })
        }
        (Form::Resource(uri), Ok(data)) => {
            let csd = uri == RESOURCES[1][0];
            let text = match data.get("csd").and_then(Value::as_str) {
                Some(text) if csd => text.to_owned(),
                _ => data.to_string(),
            };
            let mime = if csd {
                "text/plain"
            } else {
                "application/json"
            };
            json!({"contents": [{"uri": uri, "mimeType": mime, "text": text}]})
        }
        (Form::Resource(_), Err(failure)) => {
            // Electron's split between a bad request and a server fault.
            let code = match failure.code {
                "ACCESS_DENIED" | "ENGINE_UNAVAILABLE" | "CANCELLED" | "BUSY"
                | "OUTPUT_REJECTED" | "RESPONSE_TOO_LARGE" => -32603,
                _ => -32602,
            };
            let message = format!("{}: {}", failure.code, failure.message);
            return error_with_data(id, code, &message, failure_data(&failure));
        }
    };
    result_response(&id, result)
}

fn failure_data(failure: &Failure) -> Value {
    json!({"code": failure.code, "message": failure.message})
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

fn error_with_data(id: Value, code: i32, message: &str, data: Value) -> Response {
    let error = json!({"code": code, "message": message, "data": data});
    let body = json!({"jsonrpc": "2.0", "id": id, "error": error});
    Response::json("200 OK", body.to_string().into_bytes())
}
