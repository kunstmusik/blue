//! Read one project from stdin. No filesystem, compilation or runtime services.
use blue_data::project::ProjectDocument;
use serde_json::json;
use std::io;

fn main() -> io::Result<()> {
    let xml = io::read_to_string(io::stdin().lock())?;
    let mut document = ProjectDocument::default();
    if std::env::args().nth(1).as_deref() == Some("--replacements") {
        let (initial, rejected): (String, Vec<String>) = serde_json::from_str(&xml)?;
        assert!(document.load_xml(&initial, "initial", "original").ok);
        let saved = document.project().unwrap().save_xml();
        let original = document.document_id().to_owned();
        let revision = document.revision();
        let keys = document.keyed_score_timeline();
        for (index, input) in rejected.iter().enumerate() {
            assert!(
                !document
                    .load_xml(input, "invalid", &format!("bad-{index}"))
                    .ok
            );
            assert_eq!(original, document.document_id());
            assert_eq!(revision, document.revision());
            assert_eq!(keys, document.keyed_score_timeline());
            assert!(document.project().unwrap().save_xml() == saved);
        }
        assert!(document.load_xml(&saved, "recovery", "reloaded").ok);
        assert_ne!(original, document.document_id());
        assert!(document.project().unwrap().save_xml() == saved);
        return Ok(());
    }
    let report = document.load_xml(&xml, "example", "corpus");
    let saved = document.project().map(|project| {
        let saved = project.save_xml();
        assert!(project.clone().save_xml() == saved, "unstable history copy");
        let mut reopened = ProjectDocument::default();
        assert!(reopened.load_xml(&saved, "saved", "reload").ok);
        assert!(
            reopened.project().unwrap().save_xml() == saved,
            "unstable save"
        );
        saved
    });
    serde_json::to_writer(
        io::stdout().lock(),
        &json!({"report": report, "saved": saved}),
    )?;
    Ok(())
}
