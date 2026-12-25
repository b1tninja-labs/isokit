//! Detection of a UDF bridge: the ECMA-167 recognition descriptors after the ISO 9660 descriptor set.
//! Nothing of the UDF volume is parsed.

use crate::volume::FIRST_DESCRIPTOR_SECTOR;
use crate::{ByteSource, Error, Iso};

/// Local policy, not in the text: most sectors read after the ISO terminator.
const RECOGNITION_SECTORS: u32 = 64;

/// The NSR standard identifier found (ECMA-167 2/9.1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NsrIdentifier {
    /// `NSR02`, ECMA-167 2nd edition.
    Nsr02,
    /// `NSR03`, ECMA-167 3rd edition.
    Nsr03,
}

/// A sign that the image also holds a UDF (ECMA-167) volume. It says that one may have been recorded
/// (3/9.1), not that it is there or readable; reading it is another crate's work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdfBridge {
    /// Which NSR descriptor was found.
    pub nsr: NsrIdentifier,
    /// The logical sector number it sits in.
    pub sector: u32,
}

impl<S: ByteSource> Iso<S> {
    /// Look for an NSR descriptor in an extended area of the volume recognition sequence (ECMA-167
    /// 2/8.3.1) that follows the ISO 9660 descriptor set. `None` when the sequence ends, or the source
    /// ends, or 64 sectors after the set terminator have been read, without one.
    ///
    /// # Errors
    ///
    /// What the source returns when it holds a sector and cannot deliver it.
    pub fn udf_bridge(&self) -> Result<Option<UdfBridge>, Error> {
        let first = self
            .descriptors()
            .last()
            .map_or(FIRST_DESCRIPTOR_SECTOR, |d| d.sector + 1);
        let mut extended = false;
        // Structure type (BP 0), standard identifier (BP 1 to 5) and structure version (BP 6).
        let mut head = [0u8; 7];
        for sector in first..first + RECOGNITION_SECTORS {
            match self.read_sector_at(sector, 0, &mut head) {
                Ok(()) => {}
                Err(Error::Truncated) => break,
                Err(e) => return Err(e),
            }
            // The type and version ECMA-167 gives its own recognition descriptors.
            let own = head[0] == 0 && head[6] == 1;
            let nsr = match &head[1..6] {
                // ECMA-119 descriptors, such as further set terminators.
                b"CD001" => continue,
                b"BEA01" if own => {
                    extended = true;
                    continue;
                }
                b"TEA01" if own => {
                    extended = false;
                    continue;
                }
                b"BOOT2" | b"CDW02" if extended => continue,
                b"NSR02" if extended && own => NsrIdentifier::Nsr02,
                b"NSR03" if extended && own => NsrIdentifier::Nsr03,
                // The first sector that is not a valid descriptor ends the sequence.
                _ => break,
            };
            return Ok(Some(UdfBridge { nsr, sector }));
        }
        Ok(None)
    }
}
