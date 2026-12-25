//! System Use Sharing Protocol (IEEE P1281 draft 1.12): the entries of a directory record's system use field.

use alloc::vec::Vec;

use crate::Error;
use crate::volume::both32;

/// Local policy, not in the text: the most continuation areas followed for one directory record.
pub const MAX_CONTINUATIONS: usize = 8;

/// Local policy, not in the text: the most continuation bytes read for one directory record.
pub const MAX_CONTINUATION_BYTES: u32 = 8 * 1024;

/// What the `SP` entry of the root's `.` record says: the volume uses the protocol, and where the entries
/// of each record start (clause 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Susp {
    /// `LEN_SKP`: bytes to skip in the system use field of every record except the root's `.`.
    pub skip: u8,
    /// Where the `SP` entry itself starts in the root's `.` record: 0, or 14 on a CD-ROM XA disc.
    pub(crate) root_offset: u8,
}

/// One system use entry (clause 4.1), other than the `CE` and `ST` entries that steer the walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemUseEntry {
    /// The two bytes of the signature word.
    pub signature: [u8; 2],
    /// The entry version.
    pub version: u8,
    /// The data, after the four header bytes.
    pub data: Vec<u8>,
}

/// One `ER` entry (clause 5.5): an extension specification the directory hierarchy declares. The three
/// strings are the bytes as recorded; their character sets are not checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionReference {
    /// `EXT_ID`, the extension identifier.
    pub identifier: Vec<u8>,
    /// `EXT_DES`, the extension descriptor; may be empty.
    pub descriptor: Vec<u8>,
    /// `EXT_SRC`, the extension specification source.
    pub source: Vec<u8>,
    /// `EXT_VER`, the version of the extension.
    pub version: u8,
}

/// The `ER` entries of version 1, in recorded order.
pub(crate) fn extension_references(
    entries: &[SystemUseEntry],
) -> Result<Vec<ExtensionReference>, Error> {
    let bad = Error::BadSystemUse("ER entry lengths do not add up");
    let mut out = Vec::new();
    for e in entries {
        if e.signature != *b"ER" || e.version != 1 {
            continue;
        }
        // LEN_ID, LEN_DES, LEN_SRC, EXT_VER, then the three strings; LEN_ER is exactly their sum.
        let [id, des, src, version, rest @ ..] = e.data.as_slice() else {
            return Err(bad);
        };
        let (id, des, src) = (usize::from(*id), usize::from(*des), usize::from(*src));
        if rest.len() != id + des + src {
            return Err(bad);
        }
        let (identifier, rest) = rest.split_at(id);
        let (descriptor, source) = rest.split_at(des);
        out.push(ExtensionReference {
            identifier: identifier.to_vec(),
            descriptor: descriptor.to_vec(),
            source: source.to_vec(),
            version: *version,
        });
    }
    Ok(out)
}

/// Where a `CE` entry says the area goes on (clause 5.1).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Continuation {
    pub block: u32,
    pub offset: u32,
    pub len: u32,
}

/// The `SP` entry at the start of the root `.` record's system use field, if there is one.
pub(crate) fn indicator(system_use: &[u8]) -> Option<Susp> {
    [0u8, 14].into_iter().find_map(|at| {
        let e = system_use.get(usize::from(at)..usize::from(at) + 7)?;
        (e[..6] == [b'S', b'P', 7, 1, 0xBE, 0xEF]).then_some(Susp {
            skip: e[6],
            root_offset: at,
        })
    })
}

/// Parse one system use field or continuation area into `out`; returns its `CE`, if it has one.
pub(crate) fn scan(
    area: &[u8],
    out: &mut Vec<SystemUseEntry>,
) -> Result<Option<Continuation>, Error> {
    let mut next = None;
    let mut rest = area;
    // Clause 4: fewer than four bytes cannot hold an entry and are ignored.
    while rest.len() >= 4 {
        let signature = [rest[0], rest[1]];
        let len = usize::from(rest[2]);
        // Local policy: zeros where an entry would start are padding left without an `ST`.
        if signature == [0, 0] && len == 0 {
            break;
        }
        if len < 4 {
            return Err(Error::BadSystemUse("entry shorter than its header"));
        }
        if len > rest.len() {
            return Err(Error::BadSystemUse("entry runs past its area"));
        }
        let (entry, tail) = rest.split_at(len);
        rest = tail;
        match &signature {
            b"ST" => break,
            b"CE" => {
                if len != 28 || entry[3] != 1 {
                    return Err(Error::BadSystemUse("CE entry length or version"));
                }
                if next.is_some() {
                    return Err(Error::BadSystemUse("two CE entries in one area"));
                }
                next = Some(Continuation {
                    block: both32(&entry[4..12], "CE block")?,
                    offset: both32(&entry[12..20], "CE offset")?,
                    len: both32(&entry[20..28], "CE length")?,
                });
            }
            _ => out.push(SystemUseEntry {
                signature,
                version: entry[3],
                data: entry[4..].to_vec(),
            }),
        }
    }
    Ok(next)
}
