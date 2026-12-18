//! Read one project from stdin. No filesystem, compilation or runtime services.
use blue_data::project::ProjectDocument;
use serde_json::json;
use std::io;

fn main() -> io::Result<()> {
    let xml = io::read_to_string(io::stdin().lock())?;
    let mut document = ProjectDocument::default();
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
