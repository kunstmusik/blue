//! Differential test driver. Replay synthetic TypeScript responses without a JVM.
use blue_data::project::{HostReply, HostRequest, ProjectDocument};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    xml: String,
    disk: bool,
    requests: Vec<HostRequest>,
    replies: Vec<HostReply>,
    csd: String,
}

fn main() {
    let cases: Vec<Case> = serde_json::from_reader(std::io::stdin().lock()).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&case.xml, "host.blue", "host");
        assert!(report.ok, "{:?}", report.diagnostics);
        let saved = doc.project().unwrap().save_xml();
        let mut requests = Vec::new();
        let mut replies = case.replies.into_iter();
        let csd = doc
            .compile_with_host_options(case.disk, true, &mut |request| {
                requests.push(request);
                Ok(replies.next().expect("Unexpected request"))
            })
            .unwrap();
        assert_eq!(requests, case.requests);
        assert_eq!(csd, case.csd);
        assert_eq!(saved, doc.project().unwrap().save_xml());
    }
}
