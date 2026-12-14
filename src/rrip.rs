//! Rock Ridge (IEEE P1282 draft 1.12) alternate names: the `NM` entry (clause 4.1.4).

use alloc::vec::Vec;

use crate::{Error, SystemUseEntry};

/// Local policy, not in the text: the longest alternate name assembled.
pub const MAX_NAME_BYTES: usize = 1024;

const CONTINUE: u8 = 0x01;
/// `CURRENT`, `PARENT` and the implementation-specific bit 5: no name content.
const NOT_A_NAME: u8 = 0x02 | 0x04 | 0x20;

/// Join the `NM` entries of one record. `None` when it records no alternate name.
pub(crate) fn alternate_name(entries: &[SystemUseEntry]) -> Result<Option<Vec<u8>>, Error> {
    let mut name = Vec::new();
    let mut open = false;
    for e in entries {
        if e.signature != *b"NM" || e.version != 1 {
            continue;
        }
        let (&flags, content) = e
            .data
            .split_first()
            .ok_or(Error::BadSystemUse("NM entry without flags"))?;
        if flags & NOT_A_NAME != 0 {
            if open {
                return Err(Error::BadSystemUse("continued name interrupted"));
            }
            return Ok(None);
        }
        if name.len() + content.len() > MAX_NAME_BYTES {
            return Err(Error::TooLarge);
        }
        name.extend_from_slice(content);
        open = flags & CONTINUE != 0;
        if !open {
            // A name is one path component: refusing these keeps a caller's extraction inside its directory.
            if name.is_empty() || name == b"." || name == b".." {
                return Err(Error::BadSystemUse("alternate name is empty or a dot name"));
            }
            if name.contains(&b'/') || name.contains(&0) {
                return Err(Error::BadSystemUse(
                    "alternate name has a slash or a zero byte",
                ));
            }
            return Ok(Some(name));
        }
    }
    if open {
        return Err(Error::BadSystemUse("continued name never ends"));
    }
    Ok(None)
}
