//! Stage replacement files on the destination volume. No deletion fallback.
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

pub fn check(path: &Path, original: &[u8]) -> io::Result<fs::Permissions> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(io::Error::other(
            "expected an ordinary writable file (no links)",
        ));
    }
    #[cfg(unix)]
    let links = std::os::unix::fs::MetadataExt::nlink(&meta);
    // Windows provides link counts for an open file, not for path metadata.
    #[cfg(windows)]
    let links = winapi_util::file::information(fs::File::open(path)?)?.number_of_links();
    #[cfg(any(unix, windows))]
    if links != 1 {
        return Err(io::Error::other("will not overwrite a hard link"));
    }
    if fs::read(path)? != original {
        return Err(io::Error::other("file changed during inspection"));
    }
    Ok(meta.permissions())
}

pub fn stage(path: &Path, content: &[u8]) -> io::Result<NamedTempFile> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    Ok(file)
}

pub fn replace(path: &Path, original: &[u8], file: NamedTempFile) -> io::Result<()> {
    let permissions = check(path, original)?;
    file.as_file().set_permissions(permissions)?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}
