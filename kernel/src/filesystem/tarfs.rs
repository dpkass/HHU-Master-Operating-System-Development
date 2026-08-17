/*
 * TarFs - A simple read-only filesystem for accessing files in a tar archive.
 *
 * Author: Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-14
 * License: GPLv3
 */

use crate::library::once::Once;
use crate::library::spinlock::Spinlock;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::min;
use core::sync::atomic::{AtomicUsize, Ordering};
use tar_no_std::{ArchiveEntry, TarArchiveRef};

/// Global TarFs filesystem instance.
/// This instance is initialized once during kernel startup with a tar archive reference.
/// After initialization, it can be accessed via the `filesystem()` function.
static FILESYSTEM: Once<TarFs> = Once::new();

/// Initialize the global TarFs filesystem with the given tar archive reference.
/// This function should be called once during kernel startup.
/// After calling this function, the filesystem can be accessed via the `filesystem()` function.
pub fn init_filesystem(archive: TarArchiveRef<'static>) {
    FILESYSTEM.init(|| TarFs::new(archive));
}

/// Get a reference to the global TarFs filesystem instance.
/// This function panics if the filesystem has not been initialized yet.
pub fn filesystem() -> &'static TarFs {
    FILESYSTEM.get().expect("Filesystem not initialized")
}

/// A simple read-only filesystem that provides access to files stored in a tar archive.
/// It allows opening files by path, reading data, seeking within files, and getting file sizes.
pub struct TarFs {
    archive: TarArchiveRef<'static>,
    open_handles: Spinlock<BTreeMap<FileHandle, OpenFile>>,
    next_handle: AtomicUsize,
}

#[derive(Copy, Clone, PartialOrd, PartialEq, Ord, Eq, Debug)]
/// A handle representing an open file in the TarFs filesystem.
/// The filesystem returns such handles when files are opened, and they are used to access the opened files for reading.
/// This works similarly to file descriptors in Unix-like operating systems.
pub struct FileHandle(usize);

#[derive(Debug)]
/// Possible errors that can occur when interacting with the TarFs filesystem.
pub enum FsError {
    /// The specified file was not found in the archive.
    FileNotFound,
    /// The provided file handle is invalid (e.g. not opened or already closed).
    InvalidHandle,
    /// The file has reached the end and no more data can be read.
    EndOfFile,
}

/// Modes for seeking within a file, specifying the reference point for the offset.
pub enum SeekMode {
    /// Seek from the beginning of the file.
    Start,
    /// Seek from the current position in the file.
    Current,
    /// Seek from the end of the file.
    End,
}

/// An open file in the TarFs filesystem, containing the archive entry and the current read position.
struct OpenFile {
    /// The entry in the tar archive representing the file.
    /// This contains the file data and metadata.
    data: ArchiveEntry<'static>,
    /// The current read position within the file data.
    /// This is updated as data is read from the file and can be modified via seeking.
    position: usize,
}

impl TarFs {
    /// Create a new TarFs filesystem instance with the given tar archive reference.
    pub const fn new(archive: TarArchiveRef<'static>) -> Self {
        TarFs {
            archive,
            open_handles: Spinlock::new(BTreeMap::new()),
            next_handle: AtomicUsize::new(0),
        }
    }

    /// Generate the next unique file handle ID.
    fn next_handle_id(&self) -> usize {
        self.next_handle.fetch_add(1, Ordering::SeqCst)
    }

    /// Open a file by its path in the TarFs filesystem.
    /// If the file is found, a `FileHandle` is returned for accessing the opened file.
    /// If the file is not found, an `FsError::FileNotFound` error is returned.
    pub fn open(&self, mut path: &str) -> Result<FileHandle, FsError> {
        // Paths in tar archives do not start with a leading slash, so we remove it if present.
        if path.starts_with('/') {
            path = &path[1..];
        }

        // Find the entry in the archive matching the given path.
        let Some(found) = self
            .archive
            .entries()
            .find(|e| e.filename().as_str().is_ok_and(|name| name == path))
        else {
            return Err(FsError::FileNotFound);
        };

        let open_file = OpenFile {
            data: found,
            position: 0,
        };
        let handle = FileHandle(self.next_handle_id());
        self.open_handles.lock().insert(handle, open_file);

        Ok(handle)
    }

    /// Read data from an opened file into the provided buffer.
    /// The function reads up to `buffer.len()` bytes from the file starting at the current position.
    /// If the end of the file is reached, only the available bytes are read.
    /// The actual number of bytes read is returned.
    /// If the file is already at the end at the start of the read operation, an `FsError::EndOfFile` error is returned.
    /// If the provided file handle is invalid, an `FsError::InvalidHandle` error is returned.
    pub fn read(&self, handle: FileHandle, buffer: &mut [u8]) -> Result<usize, FsError> {
        let mut open_handles = self.open_handles.lock();
        let file = open_handles
            .get_mut(&handle)
            .ok_or(FsError::InvalidHandle)?;

        if file.position >= file.data.size() {
            return Err(FsError::EndOfFile);
        }

        let read_bytes = min(buffer.len(), file.data.size() - file.position);
        buffer[..read_bytes]
            .copy_from_slice(&file.data.data()[file.position..file.position + read_bytes]);

        file.position += read_bytes;

        Ok(read_bytes)
    }

    /// Seek to a new position within an opened file.
    /// The new position is calculated based on the provided offset and seek mode.
    /// Negative offsets are allowed. The resulting position is clamped to the valid range of the file (0 to file size).
    /// The function returns the new position within the file after seeking.
    /// If the provided file handle is invalid, an `FsError::InvalidHandle` error is returned.
    pub fn seek(
        &self,
        handle: FileHandle,
        offset: isize,
        mode: SeekMode,
    ) -> Result<usize, FsError> {
        let mut open_handles = self.open_handles.lock();
        let file = open_handles
            .get_mut(&handle)
            .ok_or(FsError::InvalidHandle)?;

        let new_pos = match mode {
            SeekMode::Start => offset,
            SeekMode::Current => file.position as isize + offset,
            SeekMode::End => file.data.size() as isize + offset,
        }
        .clamp(0, file.data.size() as isize) as usize;

        file.position = new_pos;
        Ok(new_pos)
    }

    /// Get the size of an opened file in bytes.
    /// If the provided file handle is invalid, an `FsError::InvalidHandle` error is returned.
    pub fn size(&self, handle: FileHandle) -> Result<usize, FsError> {
        let mut open_handles = self.open_handles.lock();
        let file = open_handles
            .get_mut(&handle)
            .ok_or(FsError::InvalidHandle)?;

        Ok(file.data.size())
    }

    /// Close an opened file and invalidate its handle.
    /// After this function returns successfully, the handle can no longer be used.
    /// If the provided file handle is invalid or already closed, an `FsError::InvalidHandle` error is returned.
    pub fn close(&self, handle: FileHandle) -> Result<(), FsError> {
        let mut open_handles = self.open_handles.lock();
        open_handles.remove(&handle).ok_or(FsError::InvalidHandle)?;

        Ok(())
    }

    /// Open the file at the given path, read its complete contents, and close it again.
    /// Empty files produce an empty vector without attempting a read past the end of the file.
    /// Return the filesystem error from opening, sizing, reading, or closing the file.
    pub fn read_all(&self, path: &str) -> Result<Vec<u8>, FsError> {
        let handle = self.open(path)?;
        let size = self.size(handle)?;
        let mut buffer = vec![0u8; size];
        if !buffer.is_empty() {
            self.read(handle, &mut buffer)?;
        }
        self.close(handle)?;
        Ok(buffer)
    }
}
