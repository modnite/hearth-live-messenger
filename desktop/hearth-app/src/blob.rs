//! The contents of a file, read like bytes in memory. A big one stays on the disk and only the parts in use are in memory.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hearth_core::error::Result;
use hearth_core::models::Attachment;
use hearth_core::session::Session;

/// From this size on a file is not loaded whole.
const BIG: u64 = 64 << 20;

#[derive(Clone)]
pub struct Blob(Arc<Kept>);

enum Kept {
    Bytes(Arc<Vec<u8>>),
    /// The file itself, and the place to delete it from when it was only fetched to look at.
    Mapped(Option<memmap2::Mmap>, Option<PathBuf>),
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Kept::Mapped(map, Some(p)) = self {
            // Windows only deletes a file nobody has open.
            map.take();
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Deref for Blob {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &*self.0 {
            Kept::Bytes(b) => b,
            Kept::Mapped(m, _) => m.as_deref().unwrap_or_default(),
        }
    }
}

impl AsRef<[u8]> for Blob {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl From<Vec<u8>> for Blob {
    fn from(b: Vec<u8>) -> Self {
        Arc::new(b).into()
    }
}

impl From<Arc<Vec<u8>>> for Blob {
    fn from(b: Arc<Vec<u8>>) -> Self {
        Blob(Arc::new(Kept::Bytes(b)))
    }
}

impl Blob {
    pub fn read(p: &Path) -> std::io::Result<Blob> {
        if std::fs::metadata(p)?.len() < BIG { Ok(std::fs::read(p)?.into()) } else { Self::map(p, None) }
    }

    fn map(p: &Path, temporary: Option<PathBuf>) -> std::io::Result<Blob> {
        let f = std::fs::File::open(p)?;
        // Sound as long as nobody shortens the file meanwhile. Windows refuses that; elsewhere it is the person's own file they are sending.
        let m = unsafe { memmap2::Mmap::map(&f)? };
        Ok(Blob(Arc::new(Kept::Mapped(Some(m), temporary))))
    }
}

/// An attachment's contents, opened when it is encrypted. A big one comes over the disk. `Ok(None)`: this computer has no key.
pub async fn fetch(s: &Session, room: &str, a: &Attachment, progress: impl FnMut(u64, Option<u64>)) -> Result<Option<Blob>> {
    if a.is_encrypted() || (a.size.max(0) as u64) < BIG {
        return Ok(s.download_attachment_with(room, a, progress).await?.map(Blob::from));
    }
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = folder();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}-{}.part", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    // Deleted too when this is given up halfway.
    struct Gone(Option<PathBuf>);
    impl Drop for Gone {
        fn drop(&mut self) {
            if let Some(p) = &self.0 {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let mut gone = Gone(Some(path.clone()));
    s.api().attachment_to_file(a.id.as_deref().unwrap_or(""), &path, progress).await?;
    let b = Blob::map(&path, Some(path.clone()))?;
    gone.0 = None;
    Ok(Some(b))
}

/// Where files are kept that are only needed for a while.
pub fn folder() -> PathBuf {
    hearth_core::store::data_dir().join("fetching")
}

/// What an earlier run did not get to delete.
pub fn clean() {
    let _ = std::fs::remove_dir_all(folder());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_file_reads_the_same_and_a_fetched_one_is_deleted_after() {
        let p = std::env::temp_dir().join(format!("hearth-blob-{}", std::process::id()));
        std::fs::write(&p, b"small").unwrap();
        assert_eq!(&*Blob::read(&p).unwrap(), b"small");
        let a = Blob::map(&p, Some(p.clone())).unwrap();
        let b = a.clone();
        assert_eq!(&*a, b"small");
        drop(a);
        assert!(p.exists());
        drop(b);
        assert!(!p.exists());
    }
}
