//! An opened volume: lookup by path and bounded reads.

use alloc::vec;
use alloc::vec::Vec;

use crate::volume::{self, DescriptorInfo};
use crate::{ByteSource, DirRecord, Error, PrimaryVolume, SECTOR_SIZE};

/// Local policy, not in the text: the largest directory this reader will load (16 MiB). A directory is
/// one file section (7.8.1.1) with a 32-bit length, so a hostile image can claim 4 GiB.
pub const MAX_DIR_BYTES: u32 = 16 * 1024 * 1024;

/// An ISO 9660 volume over a [`ByteSource`].
#[derive(Debug)]
pub struct Iso<S: ByteSource> {
    source: S,
    descriptors: Vec<DescriptorInfo>,
    primary: PrimaryVolume,
}

impl<S: ByteSource> Iso<S> {
    /// Read the volume descriptor set and keep the primary volume descriptor.
    ///
    /// # Errors
    ///
    /// [`Error::NotIso9660`] when logical sector 16 or a later descriptor is not `CD001`;
    /// [`Error::Truncated`] when the source ends first; [`Error::NoPrimary`], [`Error::NoTerminator`],
    /// [`Error::BadDescriptor`], [`Error::BothByteOrder`] and [`Error::BadBlockSize`] when the
    /// primary descriptor breaks the text.
    pub fn open(source: S) -> Result<Self, Error> {
        let (descriptors, primary) = volume::scan(&source)?;
        Ok(Self {
            source,
            descriptors,
            primary,
        })
    }

    /// The primary volume descriptor.
    #[must_use]
    pub const fn primary(&self) -> &PrimaryVolume {
        &self.primary
    }

    /// Every descriptor of the set, in order, with its kind and version.
    #[must_use]
    pub fn descriptors(&self) -> &[DescriptorInfo] {
        &self.descriptors
    }

    /// The root directory record.
    #[must_use]
    pub const fn root(&self) -> &DirRecord {
        &self.primary.root
    }

    fn block(&self) -> u64 {
        u64::from(self.primary.logical_block_size)
    }

    /// Byte offset of the data of `rec` (after any extended attribute record, 7.4.4.3), checked to lie
    /// inside the declared volume space and inside the source.
    fn data_range(&self, rec: &DirRecord) -> Result<u64, Error> {
        let start = (u64::from(rec.extent) + u64::from(rec.extended_attribute_len)) * self.block();
        let end = start + u64::from(rec.data_len);
        if end > u64::from(self.primary.volume_space_size) * self.block() {
            return Err(Error::OutOfVolume);
        }
        if end > self.source.len() {
            return Err(Error::Truncated);
        }
        Ok(start)
    }

    /// Every record of a directory, including the `.` and `..` entries, in recorded order.
    ///
    /// # Errors
    ///
    /// [`Error::NotADirectory`], [`Error::TooLarge`] over [`MAX_DIR_BYTES`], [`Error::OutOfVolume`],
    /// [`Error::Truncated`], or [`Error::BadRecord`] and [`Error::BothByteOrder`] for a bad record.
    pub fn read_dir(&self, dir: &DirRecord) -> Result<Vec<DirRecord>, Error> {
        if !dir.is_directory() {
            return Err(Error::NotADirectory);
        }
        if dir.data_len > MAX_DIR_BYTES {
            return Err(Error::TooLarge);
        }
        let start = self.data_range(dir)?;
        let mut data = vec![0u8; dir.data_len as usize];
        self.source.read_at(start, &mut data)?;
        let sector = SECTOR_SIZE as usize;
        let mut records = Vec::new();
        let mut pos = 0;
        while pos < data.len() {
            let sector_end = ((pos / sector + 1) * sector).min(data.len());
            if data[pos] == 0 {
                // 7.8.1.2: unused bytes after the last record of a sector are zero.
                pos = sector_end;
                continue;
            }
            let (record, len) = DirRecord::parse(&data[pos..sector_end])?;
            records.push(record);
            pos += len;
        }
        Ok(records)
    }

    /// Find a file or directory by `/`-separated path from the root. Empty components are skipped; `.`
    /// and `..` are refused. Names compare as [`DirRecord::matches_name`] says.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`], [`Error::NotADirectory`] for a non-directory in the middle of the path,
    /// [`Error::InvalidPath`], and anything [`read_dir`](Self::read_dir) returns.
    pub fn lookup(&self, path: &str) -> Result<DirRecord, Error> {
        let mut current = self.primary.root.clone();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            if part == "." || part == ".." {
                return Err(Error::InvalidPath);
            }
            let entries = self.read_dir(&current)?;
            current = entries
                .into_iter()
                .find(|r| r.matches_name(part))
                .ok_or(Error::NotFound)?;
        }
        Ok(current)
    }

    fn check_file(rec: &DirRecord) -> Result<(), Error> {
        if rec.is_directory() {
            return Err(Error::IsADirectory);
        }
        if rec.is_interleaved() {
            return Err(Error::Interleaved);
        }
        if rec.flags.is_multi_extent() {
            return Err(Error::MultiExtent);
        }
        Ok(())
    }

    /// Read up to `buf.len()` bytes of a file starting at byte `offset`; returns how many were read,
    /// which is less than `buf.len()` only at the end of the file and 0 at or past it.
    ///
    /// # Errors
    ///
    /// [`Error::IsADirectory`], [`Error::Interleaved`], [`Error::MultiExtent`],
    /// [`Error::OutOfVolume`] when the extent leaves the volume space, [`Error::Truncated`] when it
    /// leaves the source.
    pub fn read_file_at(
        &self,
        rec: &DirRecord,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        Self::check_file(rec)?;
        let start = self.data_range(rec)?;
        let length = u64::from(rec.data_len);
        if offset >= length {
            return Ok(0);
        }
        let n = usize::try_from(length - offset).map_or(buf.len(), |rest| rest.min(buf.len()));
        self.source.read_at(start + offset, &mut buf[..n])?;
        Ok(n)
    }

    /// Read a whole file into memory, refusing one longer than `max_len` bytes.
    ///
    /// # Errors
    ///
    /// [`Error::TooLarge`] when the file is longer than `max_len`, and those of
    /// [`read_file_at`](Self::read_file_at). The extent is checked against the source before any
    /// buffer is allocated.
    pub fn read_file(&self, rec: &DirRecord, max_len: u64) -> Result<Vec<u8>, Error> {
        Self::check_file(rec)?;
        if u64::from(rec.data_len) > max_len {
            return Err(Error::TooLarge);
        }
        self.data_range(rec)?;
        let mut out = vec![0u8; rec.data_len as usize];
        let n = self.read_file_at(rec, 0, &mut out)?;
        out.truncate(n);
        Ok(out)
    }
}
