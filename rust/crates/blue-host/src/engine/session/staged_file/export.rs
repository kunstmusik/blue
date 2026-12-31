//! Only a new offline export may use an exFAT directory pin. Recording
//! cleanup and replacement instruments still require the full FILE_ID_INFO.
use super::{
    BACKUP_SEMANTICS, Identity, OPEN_REPARSE_POINT, READ_ATTRIBUTES, REPARSE_POINT,
    delete_on_close, open_entry,
};
use std::{
    ffi::c_void,
    fs::{File, Metadata, OpenOptions},
    io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
    ptr::null_mut,
};

pub struct WindowsExportDirectory {
    key: DirectoryKey,
    handle: File,
}

#[derive(PartialEq)]
enum DirectoryKey {
    Extended(Identity),
    ExFat {
        local_path: Vec<u16>,
        volume: u32,
        index: u64,
    },
}

impl WindowsExportDirectory {
    pub fn pin(path: &Path) -> io::Result<(Self, Metadata)> {
        let (handle, metadata) = open_entry(path, false)?;
        match Identity::read(&handle) {
            Ok(id) => Ok((
                Self {
                    key: DirectoryKey::Extended(id),
                    handle,
                },
                metadata,
            )),
            Err(error) if metadata.is_dir() && unsupported_id(&error) => {
                // FAT indexes can change on rename or be reused. Bind the
                // same directory without delete sharing before accepting it.
                let key = exfat_key(&handle)?;
                let (pinned, metadata) = open_entry(path, true)?;
                if !metadata.is_dir() || exfat_key(&pinned)? != key || exfat_key(&handle)? != key {
                    return Err(io::Error::other("The exFAT export directory changed."));
                }
                Ok((
                    Self {
                        key,
                        handle: pinned,
                    },
                    metadata,
                ))
            }
            Err(error) => Err(error),
        }
    }

    pub fn matches(&self, path: &Path) -> io::Result<bool> {
        let (current, _) = Self::pin(path)?;
        if self.is_exfat() && exfat_key(&self.handle)? != self.key {
            return Ok(false);
        }
        Ok(self.key == current.key)
    }

    /// FAT file indexes can be reassigned when an entry moves. Query both
    /// live handles at every verification, including after a successful move.
    pub fn same_exfat_entry(original: &File, current: &File) -> io::Result<bool> {
        Ok(exfat_key(original)? == exfat_key(current)?)
    }

    /// Cleanup holds the candidate against rename through the live identity
    /// check and deletion. A WAV also has a captured length and write time.
    /// A private CSD stage retains its writer, so it needs write sharing.
    pub fn remove_exfat_entry(
        original: &File,
        path: &Path,
        wave_stamp: Option<&Metadata>,
    ) -> io::Result<()> {
        const DELETE: u32 = 0x10000;
        const SHARE_READ: u32 = 1;
        const SHARE_WRITE: u32 = 2;
        let sharing = if wave_stamp.is_some() {
            SHARE_READ
        } else {
            SHARE_READ | SHARE_WRITE
        };
        let candidate = match OpenOptions::new()
            .read(true)
            .access_mode(DELETE | READ_ATTRIBUTES)
            .share_mode(sharing)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(path)
        {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        };
        let entry = candidate.metadata()?;
        if entry.file_attributes() & REPARSE_POINT != 0
            || entry.is_dir() != original.metadata()?.is_dir()
            || !Self::same_exfat_entry(original, &candidate)?
        {
            return Ok(());
        }
        if let Some(stamp) = wave_stamp
            && (!entry.is_file()
                || entry.len() != stamp.len()
                || entry.modified()? != stamp.modified()?)
        {
            return Ok(());
        }
        delete_on_close(&candidate)
    }

    pub fn is_exfat(&self) -> bool {
        matches!(self.key, DirectoryKey::ExFat { .. })
    }
}

fn unsupported_id(error: &io::Error) -> bool {
    // ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, ERROR_INVALID_PARAMETER.
    matches!(error.raw_os_error(), Some(1 | 50 | 87))
}

// BY_HANDLE_FILE_INFORMATION. FILETIME is two DWORDs, not an aligned u64.
#[repr(C)]
#[derive(Default)]
struct FileInformation {
    attributes: u32,
    times: [[u32; 2]; 3],
    volume: u32,
    size: [u32; 2],
    links: u32,
    index_high: u32,
    index_low: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetVolumeInformationByHandleW(
        handle: *mut c_void,
        label: *mut u16,
        label_len: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        filesystem: *mut u16,
        len: u32,
    ) -> i32;
    fn GetFinalPathNameByHandleW(handle: *mut c_void, path: *mut u16, len: u32, flags: u32) -> u32;
    fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInformation) -> i32;
}

fn exfat_key(file: &File) -> io::Result<DirectoryKey> {
    let handle = file.as_raw_handle();
    let mut name = [0_u16; 32];
    // SAFETY: the file and output buffer live through the synchronous call.
    // Unused optional outputs are null.
    if unsafe {
        GetVolumeInformationByHandleW(
            handle,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    } == 0
    {
        return Err(query_error("volume filesystem"));
    }
    if !String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())])
        .eq_ignore_ascii_case("exFAT")
    {
        return Err(io::Error::other(
            "Cannot verify this output filesystem without FileIdInfo.",
        ));
    }

    // A network share has no local volume GUID. Keep the normalized
    // GUID-qualified name as an additional check against a remapped drive.
    const VOLUME_NAME_GUID: u32 = 1;
    let mut local_path = vec![0_u16; 32_768];
    // SAFETY: the borrowed handle and writable UTF-16 buffer remain valid
    // for the call and the count is in UTF-16 code units.
    let len = unsafe {
        GetFinalPathNameByHandleW(
            handle,
            local_path.as_mut_ptr(),
            local_path.len() as u32,
            VOLUME_NAME_GUID,
        )
    } as usize;
    if len == 0 {
        return Err(query_error("local volume GUID"));
    }
    const LOCAL_VOLUME: &str = r"\\?\Volume{";
    if len >= local_path.len()
        || !local_path
            .iter()
            .copied()
            .take(LOCAL_VOLUME.len())
            .eq(LOCAL_VOLUME.encode_utf16())
    {
        return Err(io::Error::other("Expected a local exFAT export directory."));
    }
    local_path.truncate(len);

    let mut info = FileInformation::default();
    // SAFETY: the borrowed handle and repr(C) BY_HANDLE_FILE_INFORMATION
    // buffer remain valid throughout the synchronous call.
    if unsafe { GetFileInformationByHandle(handle, &raw mut info) } == 0 {
        return Err(query_error("exFAT entry index"));
    }
    let index = (u64::from(info.index_high) << 32) | u64::from(info.index_low);
    if index == 0 {
        return Err(io::Error::other("Missing exFAT entry identity."));
    }
    Ok(DirectoryKey::ExFat {
        local_path,
        volume: info.volume,
        index,
    })
}

fn query_error(query: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::new(error.kind(), format!("Cannot verify {query}: {error}"))
}

#[test]
fn only_unsupported_file_id_queries_can_try_exfat() {
    for code in [1, 50, 87] {
        assert!(unsupported_id(&io::Error::from_raw_os_error(code)));
    }
    for code in [2, 5, 32, 1117] {
        assert!(!unsupported_id(&io::Error::from_raw_os_error(code)));
    }
    assert!(!unsupported_id(&io::Error::other("Missing file identity")));
}
