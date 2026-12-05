//! Read-only, sans-I/O reader for ISO 9660 / ECMA-119 volumes.
//!
//! The crate never opens a file. The caller supplies a [`ByteSource`] (a slice, a memory map, positioned
//! reads, a range request) and the reader asks for exactly the ranges it needs. Hostile input is an
//! error, never a panic: every length, count and location read from the volume is checked against the
//! volume and a cap before it sizes a buffer or a loop. There is no `unsafe` and there are no
//! dependencies.
//!
//! M1 reads the primary volume descriptor, directory records, a path by name, and bounded file reads.
//! Joliet, Rock Ridge, El Torito and the path tables are rows of `ROADMAP.md` that are not built; a
//! volume that needs them is read as the plain ISO 9660 volume it also is, with ISO names.
//!
//! ```
//! use isokit::Iso;
//!
//! // Not a volume: sector 16 is zeros.
//! let image = vec![0u8; 18 * 2048];
//! assert!(Iso::open(&image[..]).is_err());
//! ```
#![no_std]

extern crate alloc;

mod dir;
mod error;
mod iso;
mod source;
mod volume;

pub use dir::{DirRecord, FileFlags};
pub use error::Error;
pub use iso::{Iso, MAX_DIR_BYTES};
pub use source::ByteSource;
pub use volume::{DescriptorInfo, DescriptorKind, PrimaryVolume};

/// The logical sector size this reader assumes (ECMA-119 7.1.2: 2 048 or larger; a CD-ROM image is
/// 2 048).
pub const SECTOR_SIZE: u32 = 2048;
