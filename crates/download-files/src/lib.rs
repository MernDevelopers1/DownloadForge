//! DownloadForge Files: Safe chunk writes, sparse allocation, and segment assembly.

pub mod checksum;
pub mod filename;
pub use checksum::{
    compute_bytes_checksum, compute_file_checksum, verify_file_checksum, ChecksumAlgorithm,
    ExpectedChecksum,
};
pub use filename::{
    extension_from_mime, limit_filename_len, parse_content_disposition, resolve_download_filename,
};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileStorageFormat {
    #[default]
    PreallocatedPositional,
    SegmentParts,
}

/// Positional thread-safe writer for preallocated/single-file chunk writing.
#[derive(Clone, Debug)]
pub struct PositionalWriter {
    path: PathBuf,
    file: Arc<std::fs::File>,
}

impl PositionalWriter {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, FileError> {
        let path = path.as_ref().to_path_buf();
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        Ok(Self {
            path,
            file: Arc::new(file),
        })
    }

    pub fn write_at(&self, offset: u64, buf: &[u8]) -> Result<(), FileError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            self.file.write_all_at(buf, offset)?;
            Ok(())
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut written = 0;
            while written < buf.len() {
                let n = self
                    .file
                    .seek_write(&buf[written..], offset + written as u64)?;
                if n == 0 {
                    return Err(FileError::Io(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "failed to write whole buffer",
                    )));
                }
                written += n;
            }
            Ok(())
        }
        #[cfg(not(any(unix, windows)))]
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut clone = self.file.try_clone()?;
            clone.seek(SeekFrom::Start(offset))?;
            clone.write_all(buf)?;
            Ok(())
        }
    }

    pub fn set_len(&self, len: u64) -> Result<(), FileError> {
        self.file.set_len(len)?;
        Ok(())
    }

    pub fn sync_all(&self) -> Result<(), FileError> {
        self.file.sync_all()?;
        Ok(())
    }

    pub fn len(&self) -> Result<u64, FileError> {
        Ok(self.file.metadata()?.len())
    }

    pub fn is_empty(&self) -> Result<bool, FileError> {
        Ok(self.len()? == 0)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Error, Debug)]
pub enum FileError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Destination collision: {0}")]
    Collision(String),
    #[error("File already exists: {0:?}")]
    AlreadyExists(PathBuf),
    #[error("Invalid filename: {0}")]
    InvalidFilename(String),
    #[error("Integrity check failed: {0}")]
    Integrity(String),
}

/// Action to take when a file with the target name already exists in the destination folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileExistsPolicy {
    #[default]
    Rename,
    Overwrite,
    Ask,
}

/// Sanitizes a filename, stripping directory traversal and illegal characters.
pub fn sanitize_filename(input: &str) -> String {
    let raw = Path::new(input)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("download");

    // Replace illegal characters: / \ : * ? " < > | \0-\x1f
    let mut sanitized: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if (c as u32) < 32 => '_',
            c => c,
        })
        .collect();

    // Check reserved Windows device names
    let upper = sanitized.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    let is_reserved = matches!(
        stem,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );

    if is_reserved {
        sanitized = format!("_{}", sanitized);
    }

    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        "download".to_string()
    } else {
        sanitized
    }
}

/// Resolves a collision-free file path by appending `(1)`, `(2)`, etc. if file exists.
pub async fn resolve_unique_path(dir: &Path, filename: &str) -> PathBuf {
    let sanitized = sanitize_filename(filename);
    let initial = dir.join(&sanitized);
    if !fs::try_exists(&initial).await.unwrap_or(false) {
        return initial;
    }

    let p = Path::new(&sanitized);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p.extension().and_then(|e| e.to_str());

    let mut counter = 1;
    loop {
        let candidate_name = match ext {
            Some(e) => format!("{} ({}).{}", stem, counter, e),
            None => format!("{} ({})", stem, counter),
        };
        let candidate = dir.join(candidate_name);
        if !fs::try_exists(&candidate).await.unwrap_or(false) {
            return candidate;
        }
        counter += 1;
    }
}

/// Resolves the destination file path according to the configured [`FileExistsPolicy`].
pub async fn resolve_destination_path(
    dir: &Path,
    filename: &str,
    policy: FileExistsPolicy,
) -> Result<PathBuf, FileError> {
    let sanitized = sanitize_filename(filename);
    let initial = dir.join(&sanitized);
    let exists = fs::try_exists(&initial).await.unwrap_or(false);
    if !exists {
        return Ok(initial);
    }
    match policy {
        FileExistsPolicy::Rename => Ok(resolve_unique_path(dir, &sanitized).await),
        FileExistsPolicy::Overwrite => Ok(initial),
        FileExistsPolicy::Ask => Err(FileError::AlreadyExists(initial)),
    }
}

#[derive(Clone, Debug)]
pub struct FileManager {
    parts_directory: PathBuf,
    format: FileStorageFormat,
}

impl FileManager {
    pub fn new<P: Into<PathBuf>>(parts_directory: P) -> Self {
        Self {
            parts_directory: parts_directory.into(),
            format: FileStorageFormat::PreallocatedPositional,
        }
    }

    pub fn with_format(mut self, format: FileStorageFormat) -> Self {
        self.format = format;
        self
    }

    pub fn format(&self) -> FileStorageFormat {
        self.format
    }

    pub async fn init(&self) -> Result<(), FileError> {
        fs::create_dir_all(&self.parts_directory).await?;
        Ok(())
    }

    pub fn job_parts_dir(&self, job_id: &str) -> PathBuf {
        self.parts_directory.join(job_id)
    }

    pub async fn ensure_job_dir(&self, job_id: &str) -> Result<PathBuf, FileError> {
        let dir = self.job_parts_dir(job_id);
        fs::create_dir_all(&dir).await?;
        Ok(dir)
    }

    pub fn data_part_path(&self, job_id: &str) -> PathBuf {
        self.parts_directory.join(job_id).join("data.dfpart")
    }

    pub async fn data_part_len(&self, job_id: &str) -> Result<u64, FileError> {
        match fs::metadata(self.data_part_path(job_id)).await {
            Ok(m) => Ok(m.len()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn preallocate_data_file(
        &self,
        job_id: &str,
        total_bytes: u64,
    ) -> Result<(), FileError> {
        self.ensure_job_dir(job_id).await?;
        let path = self.data_part_path(job_id);
        tokio::task::spawn_blocking(move || -> Result<(), std::io::Error> {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)?;

            // Reserve real blocks so a full disk fails here (ENOSPC -> IO_DISK_FULL) instead of
            // midway through the transfer. `set_len` alone only makes a sparse file.
            #[cfg(target_os = "linux")]
            if total_bytes > 0 {
                use std::os::unix::io::AsRawFd;
                // SAFETY: `file` is open for writing for the duration of the call.
                let rc =
                    unsafe { libc::fallocate(file.as_raw_fd(), 0, 0, total_bytes as libc::off_t) };
                if rc != 0 {
                    let err = std::io::Error::last_os_error();
                    match err.raw_os_error() {
                        // Filesystem cannot preallocate (e.g. some FUSE/NFS mounts): sparse is fine.
                        Some(libc::EOPNOTSUPP) | Some(libc::ENOSYS) => {}
                        _ => return Err(err),
                    }
                }
            }

            file.set_len(total_bytes)?;
            Ok(())
        })
        .await
        .map_err(|e| FileError::Io(std::io::Error::other(e)))?
        .map_err(FileError::Io)?;
        Ok(())
    }

    pub async fn open_positional_writer(
        &self,
        job_id: &str,
        total_bytes: Option<u64>,
    ) -> Result<PositionalWriter, FileError> {
        self.ensure_job_dir(job_id).await?;
        if let Some(total) = total_bytes {
            self.preallocate_data_file(job_id, total).await?;
        }
        let path = self.data_part_path(job_id);
        PositionalWriter::open(&path)
    }

    pub async fn finalize_data_file(
        &self,
        job_id: &str,
        destination: &Path,
        expected_total: Option<u64>,
    ) -> Result<u64, FileError> {
        let data_path = self.data_part_path(job_id);
        if !fs::try_exists(&data_path).await.unwrap_or(false) {
            return Err(FileError::Integrity(format!(
                "missing data file: {}",
                data_path.display()
            )));
        }

        let meta = fs::metadata(&data_path).await?;
        let actual_len = meta.len();

        if let Some(expected) = expected_total {
            if actual_len != expected {
                return Err(FileError::Integrity(format!(
                    "data file length mismatch: {} bytes on disk, expected {}",
                    actual_len, expected
                )));
            }
        }

        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).await?;
        }

        // Attempt atomic rename first
        if let Err(e) = fs::rename(&data_path, destination).await {
            #[cfg(unix)]
            let is_cross_device = e.raw_os_error() == Some(libc::EXDEV);
            #[cfg(not(unix))]
            let is_cross_device = false;

            if is_cross_device || e.kind() == std::io::ErrorKind::CrossesDevices {
                let temp_dest = match destination.file_name() {
                    Some(name) => {
                        let mut temp_name = name.to_os_string();
                        temp_name.push(".dfpart");
                        destination.with_file_name(temp_name)
                    }
                    None => {
                        return Err(FileError::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "invalid destination path",
                        )));
                    }
                };

                // Copy to temporary part file on destination device
                if let Err(copy_err) = fs::copy(&data_path, &temp_dest).await {
                    let _ = fs::remove_file(&temp_dest).await;
                    return Err(FileError::Io(copy_err));
                }

                // Force durability on destination disk before renaming
                let sync_res = {
                    let td = temp_dest.clone();
                    tokio::task::spawn_blocking(move || {
                        let f = std::fs::File::open(&td)?;
                        f.sync_all()
                    })
                    .await
                };
                if let Err(sync_err) = sync_res.unwrap_or_else(|e| Err(std::io::Error::other(e))) {
                    let _ = fs::remove_file(&temp_dest).await;
                    return Err(FileError::Io(sync_err));
                }

                // Atomic rename on destination device
                if let Err(rename_err) = fs::rename(&temp_dest, destination).await {
                    let _ = fs::remove_file(&temp_dest).await;
                    return Err(FileError::Io(rename_err));
                }

                // Clean up source part file
                let _ = fs::remove_file(&data_path).await;
            } else {
                return Err(FileError::Io(e));
            }
        }

        Ok(actual_len)
    }

    pub fn part_path(&self, job_id: &str, index: usize) -> PathBuf {
        self.parts_directory
            .join(job_id)
            .join(format!("{}.part", index))
    }

    /// Opens or creates a part file in append mode.
    pub async fn open_part_append(
        &self,
        job_id: &str,
        index: usize,
    ) -> Result<fs::File, FileError> {
        self.ensure_job_dir(job_id).await?;
        let path = self.part_path(job_id, index);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .await?;
        Ok(file)
    }

    /// Assembles all segment part files in sequence into the final destination file.
    pub async fn assemble_parts(
        &self,
        job_id: &str,
        segment_indices: &[usize],
        destination: &Path,
    ) -> Result<u64, FileError> {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).await?;
        }

        let mut dest_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(destination)
            .await?;

        let mut total_written: u64 = 0;
        let mut buffer = vec![0u8; 64 * 1024]; // 64 KB streaming buffer

        for &idx in segment_indices {
            let part_file_path = self.part_path(job_id, idx);
            if fs::try_exists(&part_file_path).await.unwrap_or(false) {
                let mut part_file = fs::File::open(&part_file_path).await?;
                loop {
                    let n = part_file.read(&mut buffer).await?;
                    if n == 0 {
                        break;
                    }
                    dest_file.write_all(&buffer[..n]).await?;
                    total_written += n as u64;
                }
            }
        }

        dest_file.sync_all().await?;
        Ok(total_written)
    }

    /// Current on-disk length of a part file (0 if it does not exist).
    pub async fn part_len(&self, job_id: &str, index: usize) -> Result<u64, FileError> {
        match fs::metadata(self.part_path(job_id, index)).await {
            Ok(m) => Ok(m.len()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(e.into()),
        }
    }

    /// Truncates a part file to `len` bytes (used to discard unverified data before a retry).
    pub async fn truncate_part(
        &self,
        job_id: &str,
        index: usize,
        len: u64,
    ) -> Result<(), FileError> {
        self.ensure_job_dir(job_id).await?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(self.part_path(job_id, index))
            .await?;
        file.set_len(len).await?;
        Ok(())
    }

    /// Assembles parts after verifying that each part file holds exactly the expected number of
    /// bytes. Writes to a temporary sibling and renames it into place only after the total length
    /// matches, so a corrupt or partial file is never visible under the final name.
    pub async fn assemble_parts_checked(
        &self,
        job_id: &str,
        parts: &[(usize, u64)],
        destination: &Path,
    ) -> Result<u64, FileError> {
        for &(idx, expected) in parts {
            let actual = self.part_len(job_id, idx).await?;
            if actual != expected {
                return Err(FileError::Integrity(format!(
                    "part {} has {} bytes, expected {}",
                    idx, actual, expected
                )));
            }
        }
        let expected_total: u64 = parts.iter().map(|&(_, len)| len).sum();
        let tmp = destination.with_file_name(format!(
            ".{}.dfassemble",
            destination
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("download")
        ));
        let indices: Vec<usize> = parts.iter().map(|&(i, _)| i).collect();
        let written = match self.assemble_parts(job_id, &indices, &tmp).await {
            Ok(n) => n,
            Err(e) => {
                let _ = fs::remove_file(&tmp).await;
                return Err(e);
            }
        };
        if written != expected_total {
            let _ = fs::remove_file(&tmp).await;
            return Err(FileError::Integrity(format!(
                "assembled {} bytes, expected {}",
                written, expected_total
            )));
        }
        fs::rename(&tmp, destination).await?;
        Ok(written)
    }

    /// Cleans up temporary part files after successful assembly.
    pub async fn cleanup_job_parts(&self, job_id: &str) -> Result<(), FileError> {
        let dir = self.job_parts_dir(job_id);
        if fs::try_exists(&dir).await.unwrap_or(false) {
            fs::remove_dir_all(&dir).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename("valid_name.zip"), "valid_name.zip");
        assert_eq!(sanitize_filename("bad/path/file.exe"), "file.exe");
        assert_eq!(sanitize_filename("bad:name?.mp4"), "bad_name_.mp4");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("../../../etc/passwd"), "passwd");
    }

    #[tokio::test]
    async fn test_unique_path_resolution() {
        let temp_dir = std::env::temp_dir().join(format!("df_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir).await;

        let p1 = resolve_unique_path(&temp_dir, "test.dat").await;
        assert_eq!(p1.file_name().unwrap(), "test.dat");
        let _ = fs::write(&p1, b"hello").await;

        let p2 = resolve_unique_path(&temp_dir, "test.dat").await;
        assert_eq!(p2.file_name().unwrap(), "test (1).dat");
        let _ = fs::write(&p2, b"hello 2").await;

        let p3 = resolve_unique_path(&temp_dir, "test.dat").await;
        assert_eq!(p3.file_name().unwrap(), "test (2).dat");

        let _ = fs::remove_dir_all(&temp_dir).await;
    }

    #[tokio::test]
    async fn test_part_assembly() {
        let temp_dir = std::env::temp_dir().join(format!("df_parts_{}", std::process::id()));
        let fm = FileManager::new(&temp_dir);
        let job_id = "test_job_123";

        fm.ensure_job_dir(job_id).await.unwrap();

        // Write part 0: "Hello "
        let mut f0 = fm.open_part_append(job_id, 0).await.unwrap();
        f0.write_all(b"Hello ").await.unwrap();
        f0.flush().await.unwrap();

        // Write part 1: "Download"
        let mut f1 = fm.open_part_append(job_id, 1).await.unwrap();
        f1.write_all(b"Download").await.unwrap();
        f1.flush().await.unwrap();

        // Write part 2: "Forge!"
        let mut f2 = fm.open_part_append(job_id, 2).await.unwrap();
        f2.write_all(b"Forge!").await.unwrap();
        f2.flush().await.unwrap();

        let dest = temp_dir.join("assembled.txt");
        let written = fm.assemble_parts(job_id, &[0, 1, 2], &dest).await.unwrap();

        assert_eq!(written, 20);
        let contents = fs::read_to_string(&dest).await.unwrap();
        assert_eq!(contents, "Hello DownloadForge!");

        fm.cleanup_job_parts(job_id).await.unwrap();
        assert!(!fs::try_exists(fm.job_parts_dir(job_id))
            .await
            .unwrap_or(false));

        let _ = fs::remove_dir_all(&temp_dir).await;
    }

    #[tokio::test]
    async fn test_checked_assembly_rejects_wrong_lengths() {
        let temp_dir = std::env::temp_dir().join(format!("df_checked_{}", std::process::id()));
        let fm = FileManager::new(&temp_dir);
        let job = "checked";
        for (idx, data) in [(0usize, &b"abcd"[..]), (1, &b"efgh!"[..])] {
            // part 1 deliberately overruns its 4-byte segment
            let mut f = fm.open_part_append(job, idx).await.unwrap();
            f.write_all(data).await.unwrap();
            f.flush().await.unwrap();
        }
        let dest = temp_dir.join("out.bin");

        let err = fm
            .assemble_parts_checked(job, &[(0, 4), (1, 4)], &dest)
            .await;
        assert!(matches!(err, Err(FileError::Integrity(_))));
        assert!(!fs::try_exists(&dest).await.unwrap());

        fm.truncate_part(job, 1, 4).await.unwrap();
        assert_eq!(
            fm.assemble_parts_checked(job, &[(0, 4), (1, 4)], &dest)
                .await
                .unwrap(),
            8
        );
        assert_eq!(fs::read(&dest).await.unwrap(), b"abcdefgh");

        // Missing part is an error, not silently skipped.
        let missing = fm
            .assemble_parts_checked(job, &[(0, 4), (7, 3)], &temp_dir.join("x"))
            .await;
        assert!(matches!(missing, Err(FileError::Integrity(_))));
        let _ = fs::remove_dir_all(&temp_dir).await;
    }

    #[tokio::test]
    async fn test_positional_writer_and_finalize() {
        let temp_dir = std::env::temp_dir().join(format!("df_pos_{}", std::process::id()));
        let fm = FileManager::new(&temp_dir);
        let job = "job_pos_test";

        let writer = fm.open_positional_writer(job, Some(16)).await.unwrap();
        assert_eq!(writer.len().unwrap(), 16);

        // Concurrently write two slices out of order
        writer.write_at(8, b"12345678").unwrap();
        writer.write_at(0, b"ABCDEFGH").unwrap();
        writer.sync_all().unwrap();

        let dest = temp_dir.join("final.bin");
        let written = fm.finalize_data_file(job, &dest, Some(16)).await.unwrap();
        assert_eq!(written, 16);

        let data = fs::read(&dest).await.unwrap();
        assert_eq!(data, b"ABCDEFGH12345678");

        // Verify data.dfpart was moved/renamed, not duplicated
        assert!(!fs::try_exists(fm.data_part_path(job)).await.unwrap());

        let _ = fs::remove_dir_all(&temp_dir).await;
    }

    #[tokio::test]
    async fn test_cross_device_finalize_atomic() {
        if !std::path::Path::new("/dev/shm").exists() {
            return;
        }
        let shm_dir = PathBuf::from("/dev/shm").join(format!("df_shm_{}", std::process::id()));
        let fm = FileManager::new(&shm_dir);
        let job = "job_cross_dev";

        let writer = fm
            .open_positional_writer(job, Some(64 * 1024))
            .await
            .unwrap();
        writer.write_at(0, &[0x42; 64 * 1024]).unwrap();
        writer.sync_all().unwrap();

        let local_dir = std::env::current_dir()
            .unwrap()
            .join(format!("target/test_xdev_{}", std::process::id()));
        let dest = local_dir.join("final_xdev.bin");
        let temp_part = local_dir.join("final_xdev.bin.dfpart");

        // Only meaningful if the rename really crosses devices (reviewer fix: the test used to
        // pass through the plain-rename path when both directories shared a filesystem).
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            fs::create_dir_all(&local_dir).await.unwrap();
            let src_dev = std::fs::metadata(&shm_dir).unwrap().dev();
            let dst_dev = std::fs::metadata(&local_dir).unwrap().dev();
            if src_dev == dst_dev {
                eprintln!("skipping test_cross_device_finalize_atomic: same filesystem");
                let _ = fs::remove_dir_all(&shm_dir).await;
                let _ = fs::remove_dir_all(&local_dir).await;
                return;
            }
        }

        let written = fm
            .finalize_data_file(job, &dest, Some(64 * 1024))
            .await
            .unwrap();
        assert_eq!(written, 64 * 1024);

        assert!(!fs::try_exists(&temp_part).await.unwrap());
        assert!(fs::try_exists(&dest).await.unwrap());
        let meta = fs::metadata(&dest).await.unwrap();
        assert_eq!(meta.len(), 64 * 1024);

        let _ = fs::remove_dir_all(&shm_dir).await;
        let _ = fs::remove_dir_all(&local_dir).await;
    }
}
