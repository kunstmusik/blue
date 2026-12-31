//! Windows cleanup of staged recordings and replacement instruments.
//! Rust 1.91 has no stable volume/file ID or handle-relative delete API.
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

mod export;
pub use export::WindowsExportDirectory;

#[repr(C)]
#[derive(Default, PartialEq)]
pub(crate) struct Identity {
    volume: u64,
    id: [u8; 16],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandleEx(
        handle: *mut c_void,
        class: i32,
        data: *mut c_void,
        size: u32,
    ) -> i32;
    fn SetFileInformationByHandle(
        handle: *mut c_void,
        class: i32,
        data: *const c_void,
        size: u32,
    ) -> i32;
}

const READ_ATTRIBUTES: u32 = 0x80;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const REPARSE_POINT: u32 = 0x400;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

impl Identity {
    pub(crate) fn retain(&self, path: &Path) -> io::Result<File> {
        // Holding write access can prevent the engine from opening its reader.
        // Retain only attributes, sharing read/write/delete (the Rust default).
        let original = OpenOptions::new()
            .read(true)
            .access_mode(READ_ATTRIBUTES)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        if Self::read(&original)? != *self {
            return Err(io::Error::other("File was replaced"));
        }
        Ok(original)
    }

    pub(crate) fn read(file: &File) -> io::Result<Self> {
        const FILE_ID_INFO: i32 = 18;
        let mut info = Self::default();
        // SAFETY: the borrowed handle and the writable FILE_ID_INFO buffer
        // remain live for this synchronous call. No pointers escape.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FILE_ID_INFO,
                (&raw mut info).cast(),
                size_of::<Self>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if info.id == [0; 16] {
            return Err(io::Error::other("Missing file identity"));
        }
        Ok(info)
    }

    pub(super) fn remove_if_same(&self, path: &Path) -> io::Result<()> {
        const DELETE: u32 = 0x10000;
        // Deny replacement while checking. Never follow a substituted link.
        let current = OpenOptions::new()
            .read(true)
            .access_mode(DELETE | READ_ATTRIBUTES)
            .share_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        if Self::read(&current)? != *self {
            return Ok(());
        }
        delete_on_close(&current)
    }
}

fn delete_on_close(current: &File) -> io::Result<()> {
    const FILE_DISPOSITION_INFO: i32 = 4;
    let delete = 1_u8;
    // SAFETY: FILE_DISPOSITION_INFO is a single BOOLEAN. Delete on
    // close targets the verified handle, never a second lookup by name.
    if unsafe {
        SetFileInformationByHandle(
            current.as_raw_handle(),
            FILE_DISPOSITION_INFO,
            (&raw const delete).cast(),
            std::mem::size_of_val(&delete) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Keep an entry alive through an export check, preventing reuse of its ID.
/// The caller still owns publication. This is not an atomic compare-and-rename.
pub struct WindowsPathIdentity {
    id: Identity,
    _handle: File,
}

impl PartialEq for WindowsPathIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for WindowsPathIdentity {}

impl WindowsPathIdentity {
    /// Open the leaf itself with attribute access only. Default sharing permits
    /// readers, writers and renames while the caller waits for confirmation.
    pub fn pin(path: &Path) -> io::Result<(Self, std::fs::Metadata)> {
        let (handle, metadata) = open_entry(path, false)?;
        let id = Identity::read(&handle)?;
        Ok((
            Self {
                id,
                _handle: handle,
            },
            metadata,
        ))
    }
}

fn open_entry(path: &Path, deny_delete: bool) -> io::Result<(File, std::fs::Metadata)> {
    use std::os::windows::fs::MetadataExt;
    let mut options = OpenOptions::new();
    options
        .read(true)
        .access_mode(READ_ATTRIBUTES)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS);
    if deny_delete {
        // Attribute-only opens do not enforce sharing restrictions.
        const LIST_DIRECTORY: u32 = 1;
        const SHARE_READ_WRITE: u32 = 3;
        options
            .access_mode(READ_ATTRIBUTES | LIST_DIRECTORY)
            .share_mode(SHARE_READ_WRITE);
    }
    let handle = options.open(path)?;
    let metadata = handle.metadata()?;
    if metadata.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::other("Cannot verify a reparse point."));
    }
    Ok((handle, metadata))
}
