//! Serve one project's MCP tools for the comparison with Electron in
//! rust/parity/mcp.test.mjs. Edits need no permission here, and nothing plays
//! or renders. It prints the port, a new key and the client configurations,
//! then stops when its input closes.
use blue_data::project::ProjectDocument;
use blue_host::mcp::{self, Failure, Query, edit, inspect};
use std::{io::Read, time::Duration};

fn main() -> Result<(), String> {
    let path = std::path::PathBuf::from(std::env::args_os().nth(1).ok_or("No project path")?);
    let xml = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let mut document = ProjectDocument::default();
    if !document.load_xml(&xml, "fixture.blue", "fixture").ok {
        return Err("Could not load the project".into());
    }
    let server = mcp::Server::start(0, &mcp::new_credential()?)?;
    let configs: serde_json::Map<_, _> = mcp::Client::ALL
        .into_iter()
        .map(|client| {
            let text = client.config(server.port(), server.credential());
            (client.id().to_owned(), text.into())
        })
        .collect();
    println!("{} {}", server.port(), server.credential());
    println!("{}", serde_json::Value::Object(configs));
    let input = std::thread::spawn(|| std::io::stdin().read_to_end(&mut Vec::new()));
    let mut edits = 0;
    while !input.is_finished() {
        if let Some(request) = server.next_change() {
            let Query::Change(change) = request.query() else {
                unreachable!("reads arrive apart");
            };
            let state_id = format!("fixture:{edits}");
            let result = change
                .expected
                .check(&document, &state_id)
                .and_then(|()| match &change.action {
                    edit::Action::Edit(wanted) => edit::apply(&document, wanted),
                    _ => Err(Failure::new("ENGINE_UNAVAILABLE", "No engine.")),
                })
                .map(|applied| {
                    let changed = !applied.inverse.is_empty();
                    if changed {
                        document = applied.document;
                        edits += 1;
                    }
                    let state_id = format!("fixture:{edits}");
                    edit::written(inspect::receipt(&document, &state_id), changed, &[])
                });
            request.respond(result);
        }
        let Some(request) = server.next_request() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let project = inspect::Snapshot {
            document: &document,
            state_id: format!("fixture:{edits}"),
            path: Some(&path),
            dirty: false,
        };
        let result = match request.query() {
            Query::ProjectSummary => inspect::summary(&project),
            Query::Instruments => inspect::instruments(&project),
            Query::Instrument(id) => inspect::instrument(&project, id),
            Query::ScoreObjects(query) => inspect::score_objects(&project, query),
            Query::Csd => inspect::csd(&document).and_then(|csd| {
                inspect::csd_result(inspect::receipt(&document, &project.state_id), csd)
            }),
            Query::EngineStatus => Ok(inspect::engine_status(false, "stopped", None)),
            Query::Change(_) => unreachable!("changes arrive apart"),
        };
        request.respond(result);
    }
    Ok(())
}
