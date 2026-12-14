//! An opened volume: lookup by path and bounded reads.

use alloc::vec;
use alloc::vec::Vec;

use crate::susp::{self, Continuation};
use crate::volume::{self, DescriptorInfo};
use crate::{
    ByteSource, DirRecord, Error, MAX_CONTINUATION_BYTES, MAX_CONTINUATIONS, PrimaryVolume,
    SECTOR_SIZE, Susp, SystemUseEntry, rrip,
};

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

    /// Read exactly `buf.len()` bytes starting `offset` bytes into logical sector `sector` of the image.
    /// This is for structures that address the image and not a file, such as an El Torito boot catalog
    /// or boot image, which another parser reads; this crate does not look inside them. The read is
    /// bounded by the source only, not by the declared volume space.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] when the range leaves the source (nothing is read), or what the source returns.
    pub fn read_sector_at(&self, sector: u32, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let start = (u64::from(sector) * u64::from(SECTOR_SIZE))
            .checked_add(offset)
            .ok_or(Error::Truncated)?;
        let end = start
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.source.len() {
            return Err(Error::Truncated);
        }
        self.source.read_at(start, buf)
    }

    /// The root directory record.
    #[must_use]
    pub const fn root(&self) -> &DirRecord {
        &self.primary.root
    }

    fn block(&self) -> u64 {
        u64::from(self.primary.logical_block_size)
    }

    /// Byte offset of the data of a file section (after any extended attribute record, 7.4.4.3), checked
    /// to lie inside the declared volume space and inside the source.
    fn extent_range(&self, extent: u32, ear: u8, len: u32) -> Result<u64, Error> {
        let start = (u64::from(extent) + u64::from(ear)) * self.block();
        let end = start + u64::from(len);
        if end > u64::from(self.primary.volume_space_size) * self.block() {
            return Err(Error::OutOfVolume);
        }
        if end > self.source.len() {
            return Err(Error::Truncated);
        }
        Ok(start)
    }

    /// The first section of `rec`.
    fn data_range(&self, rec: &DirRecord) -> Result<u64, Error> {
        self.extent_range(rec.extent, rec.extended_attribute_len, rec.data_len)
    }

    /// Every section of `rec` as (start, length), all checked before any is used. A section on another
    /// volume of the set is refused: the source is one volume.
    fn sections(&self, rec: &DirRecord) -> Result<Vec<(u64, u64)>, Error> {
        let mut out = vec![(self.data_range(rec)?, u64::from(rec.data_len))];
        for s in &rec.further_sections {
            if s.volume_sequence_number != rec.volume_sequence_number {
                return Err(Error::BadRecord("file section on another volume"));
            }
            let start = self.extent_range(s.extent, s.extended_attribute_len, s.data_len)?;
            out.push((start, u64::from(s.data_len)));
        }
        Ok(out)
    }

    /// Every entry of a directory, including `.` and `..`, in recorded order. The records of a file in
    /// several sections are one entry (7.5.1).
    ///
    /// # Errors
    ///
    /// [`Error::NotADirectory`], [`Error::TooLarge`] over [`MAX_DIR_BYTES`], [`Error::OutOfVolume`],
    /// [`Error::Truncated`], or [`Error::BadRecord`] and [`Error::BothByteOrder`] for a bad record or a
    /// multi-extent file whose records do not reach a final one.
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
        let mut records: Vec<DirRecord> = Vec::new();
        // The last entry still waits for its final record.
        let mut open = false;
        let mut pos = 0;
        while pos < data.len() {
            let sector_end = ((pos / sector + 1) * sector).min(data.len());
            if data[pos] == 0 {
                // 7.8.1.2: unused bytes after the last record of a sector are zero.
                pos = sector_end;
                continue;
            }
            let (record, len) = DirRecord::parse(&data[pos..sector_end])?;
            pos += len;
            let more = record.flags.is_multi_extent();
            if more && record.is_directory() {
                return Err(Error::BadRecord("directory marked multi-extent"));
            }
            match records.last_mut() {
                Some(file) if open => file.join(record)?,
                _ => records.push(record),
            }
            open = more;
        }
        if open {
            return Err(Error::BadRecord("multi-extent file has no final record"));
        }
        Ok(records)
    }

    /// Whether the volume uses the System Use Sharing Protocol: the `SP` entry of the root's `.` record.
    ///
    /// # Errors
    ///
    /// Those of reading the first sector of the root directory.
    pub fn susp(&self) -> Result<Option<Susp>, Error> {
        let root = &self.primary.root;
        let start = self.data_range(root)?;
        let mut sector = vec![0u8; root.data_len.min(SECTOR_SIZE) as usize];
        self.source.read_at(start, &mut sector)?;
        let (dot, _) = DirRecord::parse(&sector)?;
        Ok(if dot.is_self() {
            susp::indicator(&dot.system_use)
        } else {
            None
        })
    }

    /// The bytes a `CE` entry names, checked against the volume space and the source.
    fn continuation(&self, ce: Continuation) -> Result<Vec<u8>, Error> {
        let start = u64::from(ce.block) * self.block() + u64::from(ce.offset);
        let end = start + u64::from(ce.len);
        if end > u64::from(self.primary.volume_space_size) * self.block() {
            return Err(Error::OutOfVolume);
        }
        if end > self.source.len() {
            return Err(Error::Truncated);
        }
        let mut area = vec![0u8; ce.len as usize];
        self.source.read_at(start, &mut area)?;
        Ok(area)
    }

    /// The system use entries of a record, following continuation areas. `susp` is what
    /// [`susp`](Self::susp) returned.
    ///
    /// # Errors
    ///
    /// [`Error::BadSystemUse`] and [`Error::BothByteOrder`] for a malformed entry, [`Error::TooLarge`]
    /// over [`MAX_CONTINUATIONS`] areas or [`MAX_CONTINUATION_BYTES`], [`Error::OutOfVolume`] or
    /// [`Error::Truncated`] for an area that is not there.
    pub fn system_use_entries(
        &self,
        susp: Susp,
        rec: &DirRecord,
    ) -> Result<Vec<SystemUseEntry>, Error> {
        let root_dot = rec.is_self() && rec.extent == self.primary.root.extent;
        let from = if root_dot {
            susp.root_offset
        } else {
            susp.skip
        };
        let mut entries = Vec::new();
        let field = rec.system_use.get(usize::from(from)..).unwrap_or_default();
        let mut next = susp::scan(field, &mut entries)?;
        let (mut areas, mut total) = (0, 0u32);
        while let Some(ce) = next {
            areas += 1;
            total = total.saturating_add(ce.len);
            if areas > MAX_CONTINUATIONS || total > MAX_CONTINUATION_BYTES {
                return Err(Error::TooLarge);
            }
            next = susp::scan(&self.continuation(ce)?, &mut entries)?;
        }
        Ok(entries)
    }

    /// The Rock Ridge name of a record, or `None` when it has none (and for `.` and `..`). The bytes are
    /// as recorded: one path component, never empty, `.`, `..`, or holding `/` or a zero byte.
    ///
    /// # Errors
    ///
    /// [`Error::BadSystemUse`] for a broken or unsafe name, [`Error::TooLarge`] over
    /// [`MAX_NAME_BYTES`](crate::MAX_NAME_BYTES), and those of
    /// [`system_use_entries`](Self::system_use_entries).
    pub fn alternate_name(&self, susp: Susp, rec: &DirRecord) -> Result<Option<Vec<u8>>, Error> {
        if rec.is_self() || rec.is_parent() {
            return Ok(None);
        }
        rrip::alternate_name(&self.system_use_entries(susp, rec)?)
    }

    /// Find a file or directory by `/`-separated path from the root. Empty components are skipped; `.`
    /// and `..` are refused. Each component is compared first with the Rock Ridge names, byte for byte,
    /// and then with the ISO names as [`DirRecord::matches_name`] says.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`], [`Error::NotADirectory`] for a non-directory in the middle of the path,
    /// [`Error::InvalidPath`], and anything [`read_dir`](Self::read_dir) or
    /// [`alternate_name`](Self::alternate_name) returns.
    pub fn lookup(&self, path: &str) -> Result<DirRecord, Error> {
        let mut current = self.primary.root.clone();
        let mut parts = path.split('/').filter(|p| !p.is_empty()).peekable();
        if parts.peek().is_none() {
            return Ok(current);
        }
        let susp = self.susp()?;
        for part in parts {
            if part == "." || part == ".." {
                return Err(Error::InvalidPath);
            }
            let (mut posix, mut iso) = (None, None);
            for record in self.read_dir(&current)? {
                if let Some(s) = susp {
                    if self.alternate_name(s, &record)?.as_deref() == Some(part.as_bytes()) {
                        posix = Some(record);
                        break;
                    }
                }
                if iso.is_none() && record.matches_name(part) {
                    iso = Some(record);
                }
            }
            current = posix.or(iso).ok_or(Error::NotFound)?;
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
        // A record taken on its own, not joined by `read_dir`, is only part of its file.
        if rec.flags.is_multi_extent() && rec.further_sections.is_empty() {
            return Err(Error::BadRecord("multi-extent file has no final record"));
        }
        Ok(())
    }

    /// Read up to `buf.len()` bytes of a file starting at byte `offset`; returns how many were read,
    /// which is less than `buf.len()` only at the end of the file and 0 at or past it.
    ///
    /// # Errors
    ///
    /// [`Error::IsADirectory`], [`Error::Interleaved`], [`Error::BadRecord`] for a partial multi-extent
    /// record or a section on another volume, [`Error::OutOfVolume`] when an extent leaves the volume
    /// space, [`Error::Truncated`] when it leaves the source.
    pub fn read_file_at(
        &self,
        rec: &DirRecord,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        Self::check_file(rec)?;
        let mut skip = offset;
        let mut done = 0;
        for (start, length) in self.sections(rec)? {
            if done == buf.len() {
                break;
            }
            if skip >= length {
                skip -= length;
                continue;
            }
            let room = buf.len() - done;
            let n = usize::try_from(length - skip).map_or(room, |rest| rest.min(room));
            self.source
                .read_at(start + skip, &mut buf[done..done + n])?;
            done += n;
            skip = 0;
        }
        Ok(done)
    }

    /// Read a whole file into memory, refusing one longer than `max_len` bytes.
    ///
    /// # Errors
    ///
    /// [`Error::TooLarge`] when the file is longer than `max_len`, and those of
    /// [`read_file_at`](Self::read_file_at). Every extent is checked against the source before any
    /// buffer is allocated.
    pub fn read_file(&self, rec: &DirRecord, max_len: u64) -> Result<Vec<u8>, Error> {
        Self::check_file(rec)?;
        if rec.size() > max_len {
            return Err(Error::TooLarge);
        }
        self.sections(rec)?;
        let len = usize::try_from(rec.size()).map_err(|_| Error::TooLarge)?;
        let mut out = vec![0u8; len];
        let n = self.read_file_at(rec, 0, &mut out)?;
        out.truncate(n);
        Ok(out)
    }
}
