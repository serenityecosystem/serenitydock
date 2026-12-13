//! A log file that never grows past a fixed size.
//!
//! When the next write would push `serenitydock.log` over `max_bytes`, the
//! file is closed and shifted to `.1`, `.1` to `.2`, and so on; the oldest one
//! falls off. Total disk use is bounded by `max_bytes * (keep + 1)`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct RotatingFile {
    path: PathBuf,
    max_bytes: u64,
    keep: usize,
    file: Option<File>,
    written: u64,
}

impl RotatingFile {
    /// Open (append) `dir/name`. `keep` is the number of rotated copies kept.
    pub fn open(dir: &Path, name: &str, max_bytes: u64, keep: usize) -> io::Result<RotatingFile> {
        fs::create_dir_all(dir)?;
        let path = dir.join(name);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written = file.metadata()?.len();
        Ok(RotatingFile {
            path,
            max_bytes: max_bytes.max(1024),
            keep,
            file: Some(file),
            written,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn rotated(&self, n: usize) -> PathBuf {
        let mut name = self
            .path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_default();
        name.push(format!(".{n}"));
        self.path.with_file_name(name)
    }

    fn rotate(&mut self) -> io::Result<()> {
        // Close first: Windows refuses to rename an open file.
        self.file = None;
        if self.keep == 0 {
            let _ = fs::remove_file(&self.path);
        } else {
            let _ = fs::remove_file(self.rotated(self.keep));
            for n in (1..self.keep).rev() {
                let from = self.rotated(n);
                if from.exists() {
                    let _ = fs::rename(&from, self.rotated(n + 1));
                }
            }
            let _ = fs::rename(&self.path, self.rotated(1));
        }
        self.file = Some(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&self.path)?,
        );
        self.written = 0;
        Ok(())
    }
}

impl Write for RotatingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written > 0 && self.written + buf.len() as u64 > self.max_bytes {
            self.rotate()?;
        }
        // A single record bigger than the cap is cut, not allowed to blow the budget.
        let take = buf.len().min(self.max_bytes as usize);
        let file = match self.file.as_mut() {
            Some(f) => f,
            None => return Err(io::Error::other("log file is closed")),
        };
        file.write_all(&buf[..take])?;
        self.written += take as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.file.as_mut() {
            Some(f) => f.flush(),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn rotates_and_keeps_a_bounded_number_of_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RotatingFile::open(dir.path(), "app.log", 1024, 2).unwrap();
        let line = [b'x'; 100];
        for _ in 0..60 {
            log.write_all(&line).unwrap();
        }
        log.flush().unwrap();
        assert_eq!(names(dir.path()), ["app.log", "app.log.1", "app.log.2"]);
        for name in names(dir.path()) {
            let len = fs::metadata(dir.path().join(&name)).unwrap().len();
            assert!(len <= 1024, "{name} is {len} bytes");
        }
    }

    #[test]
    fn appends_to_an_existing_file_and_counts_its_size() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("app.log"), vec![b'a'; 1000]).unwrap();
        let mut log = RotatingFile::open(dir.path(), "app.log", 1024, 1).unwrap();
        log.write_all(&[b'b'; 100]).unwrap();
        assert_eq!(names(dir.path()), ["app.log", "app.log.1"]);
        assert_eq!(fs::read(dir.path().join("app.log")).unwrap(), vec![b'b'; 100]);
    }

    #[test]
    fn oversized_record_is_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RotatingFile::open(dir.path(), "app.log", 1024, 0).unwrap();
        assert_eq!(log.write(&[b'z'; 5000]).unwrap(), 5000);
        assert_eq!(fs::metadata(log.path()).unwrap().len(), 1024);
    }

    #[test]
    fn keep_zero_just_truncates() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RotatingFile::open(dir.path(), "app.log", 1024, 0).unwrap();
        for _ in 0..30 {
            log.write_all(&[b'q'; 100]).unwrap();
        }
        assert_eq!(names(dir.path()), ["app.log"]);
    }
}
