//! The extended attribute record (ECMA-119 10.5, Table 12) and the two directory record flags that speak of
//! it (10.1.7, Table 10).

use alloc::vec;
use alloc::vec::Vec;

use crate::volume::both16;
use crate::{ByteSource, DateTime, DirRecord, Error, FileFlags, Iso};

/// The bytes before the application use field (BP 1 to 250).
const FIXED_LEN: usize = 250;
/// The permission bits that grant or refuse something; the odd ones are recorded as ONE (Table 13).
const RESTRICTIONS: u16 = 0x5555;

impl FileFlags {
    /// Bit 3: the record format field of the extended attribute record is not zero (Table 10).
    #[must_use]
    pub const fn has_record_format(self) -> bool {
        self.0 & 0x08 != 0
    }

    /// Bit 4: the extended attribute record names an owner and a group and refuses some user something
    /// (Table 10).
    #[must_use]
    pub const fn is_protected(self) -> bool {
        self.0 & 0x10 != 0
    }
}

/// The permissions field (10.5.4, Table 13): bit 0 is the least significant bit of byte position 10, so the
/// field is read most significant byte first. An even bit that is ONE refuses; the odd bits are recorded
/// as ONE and mean nothing. The text lets bits 0 to 3, and on the owner's request 4 to 7, be ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions(pub u16);

impl Permissions {
    const fn allows(self, bit: u16) -> bool {
        self.0 & (1 << bit) == 0
    }

    /// Bit 0: an owner in a group of the system class of user may read.
    #[must_use]
    pub const fn system_may_read(self) -> bool {
        self.allows(0)
    }

    /// Bit 2: an owner in a group of the system class of user may execute.
    #[must_use]
    pub const fn system_may_execute(self) -> bool {
        self.allows(2)
    }

    /// Bit 4: the owner may read.
    #[must_use]
    pub const fn owner_may_read(self) -> bool {
        self.allows(4)
    }

    /// Bit 6: the owner may execute.
    #[must_use]
    pub const fn owner_may_execute(self) -> bool {
        self.allows(6)
    }

    /// Bit 8: any member of the file's group may read (else, of its members, only the owner).
    #[must_use]
    pub const fn group_may_read(self) -> bool {
        self.allows(8)
    }

    /// Bit 10: any member of the file's group may execute (else, of its members, only the owner).
    #[must_use]
    pub const fn group_may_execute(self) -> bool {
        self.allows(10)
    }

    /// Bit 12: a user outside the file's group may read.
    #[must_use]
    pub const fn others_may_read(self) -> bool {
        self.allows(12)
    }

    /// Bit 14: a user outside the file's group may execute.
    #[must_use]
    pub const fn others_may_execute(self) -> bool {
        self.allows(14)
    }
}

/// An extended attribute record (10.5, Table 12). The values are as recorded: nothing is checked against
/// the character sets or the other rules of 10.5 beyond what the type says. The 64 reserved bytes
/// (BP 183 to 246) are not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtendedAttributeRecord {
    /// Owner identification, 0 for none (BP 1 to 4).
    pub owner: u16,
    /// Group identification, 0 for none (BP 5 to 8).
    pub group: u16,
    /// Permissions (BP 9 to 10).
    pub permissions: Permissions,
    /// File creation date and time, the 17 bytes of Table 5 as recorded (BP 11 to 27).
    pub creation_date: [u8; 17],
    /// File modification date and time, raw (BP 28 to 44).
    pub modification_date: [u8; 17],
    /// File expiration date and time, raw (BP 45 to 61).
    pub expiration_date: [u8; 17],
    /// File effective date and time, raw (BP 62 to 78).
    pub effective_date: [u8; 17],
    /// Record format (BP 79): 0 not specified, 1 fixed-length, 2 and 3 variable-length records with the
    /// length word least or most significant byte first, 4 to 127 reserved, 128 to 255 for system use.
    pub record_format: u8,
    /// Record attributes (BP 80), to be ignored when the record format is 0.
    pub record_attributes: u8,
    /// Record length: fixed, or the longest; 0 when the record format is 0 (BP 81 to 84).
    pub record_length: u16,
    /// System identifier, a-characters or a1-characters (BP 85 to 116).
    pub system_identifier: [u8; 32],
    /// System use (BP 117 to 180).
    pub system_use: [u8; 64],
    /// Extended attribute record version (BP 181); always 1, any other is refused.
    pub version: u8,
    /// Application use (BP 251 on; its length is BP 247 to 250).
    pub application_use: Vec<u8>,
    /// Escape sequences of the file's character set, without the escape characters, unused positions
    /// included (after the application use; their length is BP 182).
    pub escape_sequences: Vec<u8>,
}

impl ExtendedAttributeRecord {
    /// The file creation date and time decoded; `None` when it is not specified.
    ///
    /// # Errors
    ///
    /// [`Error::BadDateTime`] when the recorded bytes are not a date and time.
    pub fn creation_time(&self) -> Result<Option<DateTime>, Error> {
        DateTime::from_volume_bytes(&self.creation_date)
    }

    /// The file modification date and time decoded; `None` when it is not specified.
    ///
    /// # Errors
    ///
    /// [`Error::BadDateTime`] when the recorded bytes are not a date and time.
    pub fn modification_time(&self) -> Result<Option<DateTime>, Error> {
        DateTime::from_volume_bytes(&self.modification_date)
    }

    /// The date and time after which the file may be regarded as obsolete; `None` when it is not
    /// specified, which means it never is (10.5.7).
    ///
    /// # Errors
    ///
    /// [`Error::BadDateTime`] when the recorded bytes are not a date and time.
    pub fn expiration_time(&self) -> Result<Option<DateTime>, Error> {
        DateTime::from_volume_bytes(&self.expiration_date)
    }

    /// The date and time from which the file may be used; `None` when it is not specified, which means
    /// at once (10.5.8).
    ///
    /// # Errors
    ///
    /// [`Error::BadDateTime`] when the recorded bytes are not a date and time.
    pub fn effective_time(&self) -> Result<Option<DateTime>, Error> {
        DateTime::from_volume_bytes(&self.effective_date)
    }

    /// Whether the record flag of a directory record says what this record does: set exactly when the
    /// record format is not 0 (Table 10).
    #[must_use]
    pub const fn agrees_with_record_flag(&self, flags: FileFlags) -> bool {
        flags.has_record_format() == (self.record_format != 0)
    }

    /// Whether the protection flag of a directory record says what this record does (Table 10). Set: an
    /// owner and a group are named and at least one even permission bit refuses. Clear: neither is named
    /// and no bit refuses.
    #[must_use]
    pub const fn agrees_with_protection_flag(&self, flags: FileFlags) -> bool {
        let refuses = self.permissions.0 & RESTRICTIONS != 0;
        if flags.is_protected() {
            self.owner != 0 && self.group != 0 && refuses
        } else {
            self.owner == 0 && self.group == 0 && !refuses
        }
    }
}

fn array<const N: usize>(b: &[u8]) -> [u8; N] {
    let mut a = [0u8; N];
    a.copy_from_slice(b);
    a
}

impl<S: ByteSource> Iso<S> {
    /// The extended attribute record of a file or directory, or `None` when it has none: its length in
    /// the directory record is 0 (10.1.3). The flags do not say whether there is one. For a file in
    /// several sections this is the record of the last section; without one there, the attributes are not
    /// specified for the file (7.4.6). The record starts the extent, also in interleaved mode (7.4.3.4).
    ///
    /// # Errors
    ///
    /// [`Error::OutOfVolume`] when the record's blocks leave the volume space, [`Error::Truncated`] when
    /// its bytes leave the source, [`Error::BothByteOrder`] for a number whose halves disagree, and
    /// [`Error::BadRecord`] for a version other than 1, a length that does not fit the blocks, or a last
    /// section on another volume.
    pub fn extended_attribute_record(
        &self,
        rec: &DirRecord,
    ) -> Result<Option<ExtendedAttributeRecord>, Error> {
        let (extent, blocks) = match rec.further_sections.last() {
            Some(last) if last.volume_sequence_number != rec.volume_sequence_number => {
                return Err(Error::BadRecord("file section on another volume"));
            }
            Some(last) => (last.extent, last.extended_attribute_len),
            None => (rec.extent, rec.extended_attribute_len),
        };
        if blocks == 0 {
            return Ok(None);
        }
        let block = u64::from(self.primary().logical_block_size);
        let start = u64::from(extent) * block;
        // At least one block of at least 512 bytes, so the fixed part always fits.
        let assigned = u64::from(blocks) * block;
        if start + assigned > u64::from(self.primary().volume_space_size) * block {
            return Err(Error::OutOfVolume);
        }
        let mut fixed = [0u8; FIXED_LEN];
        self.read_sector_at(0, start, &mut fixed)?;
        if fixed[180] != 1 {
            return Err(Error::BadRecord(
                "extended attribute record version is not 1",
            ));
        }
        let application_len = usize::from(both16(&fixed[246..250], "application use length")?);
        let variable_len = application_len + usize::from(fixed[181]);
        if (FIXED_LEN + variable_len) as u64 > assigned {
            return Err(Error::BadRecord(
                "extended attribute record runs past its blocks",
            ));
        }
        // At most 65 535 + 255 bytes.
        let mut application_use = vec![0u8; variable_len];
        self.read_sector_at(0, start + FIXED_LEN as u64, &mut application_use)?;
        let escape_sequences = application_use.split_off(application_len);
        Ok(Some(ExtendedAttributeRecord {
            owner: both16(&fixed[0..4], "owner identification")?,
            group: both16(&fixed[4..8], "group identification")?,
            permissions: Permissions(u16::from_be_bytes([fixed[8], fixed[9]])),
            creation_date: array(&fixed[10..27]),
            modification_date: array(&fixed[27..44]),
            expiration_date: array(&fixed[44..61]),
            effective_date: array(&fixed[61..78]),
            record_format: fixed[78],
            record_attributes: fixed[79],
            record_length: both16(&fixed[80..84], "record length")?,
            system_identifier: array(&fixed[84..116]),
            system_use: array(&fixed[116..180]),
            version: fixed[180],
            application_use,
            escape_sequences,
        }))
    }
}
