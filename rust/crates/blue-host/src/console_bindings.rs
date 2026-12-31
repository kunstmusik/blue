//! The read-only project copy that the consoles see. Names, fields and order
//! follow packages/blue-app/src/main/repl-console-coordinator.ts.
use blue_data::project::{ProjectCodeField, ProjectDocument};
use serde::Serialize;
use serde_json::value::RawValue;
use std::path::{MAIN_SEPARATOR, Path};

const LIMIT: usize = 4 * 1024 * 1024;
const TOO_LARGE: &str = "The project is too large for the console: its data exceeds 4 MiB.";

/// Built from one committed document. The text travels as data, never as code.
/// Serializes as the Java `bindings` object. Raw JSON keeps Electron's key order.
#[derive(Serialize)]
pub struct ConsoleBindings {
    #[serde(rename = "blueData")]
    pub(crate) data: Box<RawValue>,
    /// `blueProjectDir`, with a trailing separator, or empty without a folder.
    #[serde(rename = "blueProjectDir")]
    pub(crate) directory: String,
    #[serde(rename = "blueProject")]
    pub(crate) project: Box<RawValue>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Data<'a> {
    session_id: u64,
    file_path: Option<&'a str>,
    project_dir: Option<&'a str>,
    project_properties: Properties<'a>,
    global_orc: &'a str,
    global_sco: &'a str,
    tables_text: &'a str,
    scratch_pad: blue_data::project::ScratchPadSnapshot<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Properties<'a> {
    title: &'a str,
    author: &'a str,
    notes: &'a str,
    sample_rate: &'a str,
    ksmps: &'a str,
    nchnls: &'a str,
    #[serde(rename = "useZeroDbFS")]
    use_zero_db_fs: bool,
    #[serde(rename = "zeroDbFS")]
    zero_db_fs: &'a str,
    disk_sample_rate: &'a str,
    disk_ksmps: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Project<'a> {
    loaded: bool,
    session_id: u64,
    label: &'a str,
    file_path: Option<&'a str>,
    project_dir: Option<&'a str>,
}

impl ConsoleBindings {
    /// `file` is the saved project file. `folder` holds the project: an opened
    /// example or an import has a folder and no file.
    pub fn new(
        document: &ProjectDocument,
        file: Option<&Path>,
        folder: Option<&Path>,
    ) -> Result<Self, String> {
        let error = |error: blue_data::project::EditError| error.to_string();
        let properties = document.project_properties().map_err(error)?;
        let code = |field| document.project_code(field).map_err(error);
        // The load counter that starts each document identity.
        let session_id = document
            .document_id()
            .split(':')
            .next()
            .and_then(|sequence| sequence.parse().ok())
            .ok_or("The project has no session identity")?;
        let file_path = file.map(Path::to_string_lossy);
        let folder = folder.map(Path::to_string_lossy);
        let name = file.and_then(Path::file_name).map(|n| n.to_string_lossy());
        let title = properties.title.trim();
        let global_orc = code(ProjectCodeField::GlobalOrchestra)?;
        let global_sco = code(ProjectCodeField::GlobalScore)?;
        let tables_text = code(ProjectCodeField::Tables)?;
        let scratch_pad = document.scratch_pad().map_err(error)?;
        // JSON text is never shorter than its strings. Refuse before copying them.
        let text = [
            &properties.title,
            &properties.author,
            &properties.notes,
            &properties.sample_rate,
            &properties.ksmps,
            &properties.channels,
            &properties.zero_db,
            &properties.disk_sample_rate,
            &properties.disk_ksmps,
        ];
        let size = text.iter().map(|text| text.len()).sum::<usize>()
            + global_orc.len()
            + global_sco.len()
            + tables_text.len()
            + scratch_pad.text.len();
        if size > LIMIT {
            return Err(TOO_LARGE.into());
        }
        let raw = |value: serde_json::Result<Box<RawValue>>| value.map_err(|e| e.to_string());
        let data = raw(serde_json::value::to_raw_value(&Data {
            session_id,
            file_path: file_path.as_deref(),
            project_dir: folder.as_deref(),
            project_properties: Properties {
                title: &properties.title,
                author: &properties.author,
                notes: &properties.notes,
                sample_rate: &properties.sample_rate,
                ksmps: &properties.ksmps,
                nchnls: &properties.channels,
                use_zero_db_fs: properties.use_zero_db,
                zero_db_fs: &properties.zero_db,
                disk_sample_rate: &properties.disk_sample_rate,
                disk_ksmps: &properties.disk_ksmps,
            },
            global_orc,
            global_sco,
            tables_text,
            scratch_pad,
        }))?;
        let project = raw(serde_json::value::to_raw_value(&Project {
            loaded: true,
            session_id,
            label: match (title, name.as_deref()) {
                ("", Some(name)) => name,
                ("", None) => "Untitled",
                (title, _) => title,
            },
            file_path: file_path.as_deref(),
            project_dir: folder.as_deref(),
        }))?;
        let directory =
            folder.map_or_else(String::new, |folder| format!("{folder}{MAIN_SEPARATOR}"));
        if data.get().len() + project.get().len() + directory.len() > LIMIT {
            return Err(TOO_LARGE.into());
        }
        Ok(Self {
            data,
            project,
            directory,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_over_the_limit_is_refused_rather_than_cut() {
        let bindings = |size: usize| {
            let xml = include_str!("../../../fixtures/sine.blue").replace(
                "</blueData>",
                &format!(
                    "<scratchPadData><scratchText>{}</scratchText></scratchPadData></blueData>",
                    "a".repeat(size)
                ),
            );
            let mut document = ProjectDocument::default();
            assert!(document.load_xml(&xml, "large", "test").ok);
            ConsoleBindings::new(&document, None, None)
        };
        let empty = bindings(0).unwrap();
        let room = LIMIT - empty.data.get().len() - empty.project.get().len();
        // Each load numbers its own session, so the sizes differ by a few digits.
        let inside = bindings(room - 64).unwrap();
        assert!(inside.data.get().len() > LIMIT - 1024);
        assert!(bindings(room + 64).err().unwrap().contains("4 MiB"));
    }
}
