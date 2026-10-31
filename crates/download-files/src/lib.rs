//! DownloadForge Files: Safe chunk writes, sparse allocation, and segment assembly.

use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Error, Debug)]
pub enum FileError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Destination collision: {0}")]
    Collision(String),
    #[error("Invalid filename: {0}")]
    InvalidFilename(String),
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

#[derive(Clone, Debug)]
pub struct FileManager {
    parts_directory: PathBuf,
}

impl FileManager {
    pub fn new<P: Into<PathBuf>>(parts_directory: P) -> Self {
        Self {
            parts_directory: parts_directory.into(),
        }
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

    pub fn part_path(&self, job_id: &str, index: usize) -> PathBuf {
        self.parts_directory.join(job_id).join(format!("{}.part", index))
    }

    /// Opens or creates a part file in append mode.
    pub async fn open_part_append(&self, job_id: &str, index: usize) -> Result<fs::File, FileError> {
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
        assert!(!fs::try_exists(fm.job_parts_dir(job_id)).await.unwrap_or(false));

        let _ = fs::remove_dir_all(&temp_dir).await;
    }
}
