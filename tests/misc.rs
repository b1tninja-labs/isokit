//! Stubs for the open rows of `ROADMAP.md` named here; each is filled in when its row is built, never deleted.

#![allow(clippy::cast_possible_truncation)]

mod common;

use common::{SECTOR, multi_volume, nm, sp, volume};
use isokit::{ByteSource, Error, Iso, PathTableOccurrence, SYSTEM_AREA_BYTES, SYSTEM_AREA_SECTORS};

#[test]
fn file_multi_extent() {
    let (img, want) = multi_volume([&[], &[], &[]]);
    let iso = Iso::open(&img[..]).unwrap();
    let names: Vec<_> = iso
        .read_dir(iso.root())
        .unwrap()
        .into_iter()
        .filter(|r| !r.is_self() && !r.is_parent())
        .map(|r| (r.identifier.clone(), r.size(), r.further_sections.len()))
        .collect();
    assert_eq!(
        names,
        [
            (b"BIG.;1".to_vec(), 3052, 2),
            (b"README.TXT;1".to_vec(), 6, 0)
        ]
    );
    let f = iso.lookup("BIG").unwrap();
    assert_eq!(iso.read_file(&f, 3052).unwrap(), want);
    assert_eq!(iso.read_file(&f, 3051), Err(Error::TooLarge));
    // Reads that start and end anywhere, across both seams.
    for (offset, len) in [
        (0, 1),
        (2000, 100),
        (2047, 2),
        (2048, 100),
        (2100, 952),
        (3051, 9),
    ] {
        let mut buf = vec![0u8; len];
        let n = iso.read_file_at(&f, offset as u64, &mut buf).unwrap();
        assert_eq!(n, len.min(want.len() - offset), "{offset} {len}");
        assert_eq!(buf[..n], want[offset..offset + n], "{offset} {len}");
    }
    assert_eq!(iso.read_file_at(&f, 3052, &mut [0; 4]), Ok(0));
}

/// The root of [`multi_volume`] with the flags or the identifier of one record changed.
fn damaged(record: usize, edit: impl Fn(&mut [u8])) -> Result<usize, Error> {
    let (mut img, _) = multi_volume([&[], &[], &[]]);
    let mut at = 18 * SECTOR;
    for _ in 0..record {
        at += usize::from(img[at]);
    }
    let end = at + usize::from(img[at]);
    edit(&mut img[at..end]);
    let iso = Iso::open(&img[..]).unwrap();
    iso.read_dir(iso.root()).map(|r| r.len())
}

#[test]
fn file_multi_extent_records_must_end_in_a_final_record_of_the_same_file() {
    let bad = |r: Result<usize, Error>| matches!(r, Err(Error::BadRecord(_)));
    assert_eq!(damaged(2, |_| {}), Ok(4));
    // The next record is another file, a directory, or an associated file.
    assert!(bad(damaged(3, |r| r[33] = b'C')));
    assert!(bad(damaged(3, |r| r[25] = 0x02)));
    assert!(bad(damaged(3, |r| r[25] = 0x84)));
    // The directory ends before the final record: the last record still says "more".
    assert!(bad(damaged(5, |r| r[25] = 0x80)));
    assert!(bad(damaged(2, |r| r[25] = 0x82)));
    // A directory is one section.
    assert!(bad(damaged(1, |r| r[25] = 0x82)));
}

#[test]
fn file_multi_extent_every_section_is_checked() {
    let (mut img, _) = multi_volume([&[], &[], &[]]);
    let iso = Iso::open(&img[..]).unwrap();
    let good = iso.lookup("BIG").unwrap();
    let read = |f: &isokit::DirRecord| iso.read_file_at(f, 0, &mut [0; 1]);
    // The last section is checked even by a read that does not reach it.
    let mut f = good.clone();
    f.further_sections[1].extent = 24;
    assert_eq!(read(&f), Err(Error::OutOfVolume));
    let mut f = good.clone();
    f.further_sections[1].volume_sequence_number = 2;
    assert!(matches!(read(&f), Err(Error::BadRecord(_))));
    let mut f = good.clone();
    f.further_sections[0].interleave_gap = 1;
    assert_eq!(read(&f), Err(Error::Interleaved));
    let mut f = good.clone();
    f.further_sections[0].file_unit_size = 1;
    assert_eq!(read(&f), Err(Error::Interleaved));
    // A source cut inside a later section.
    img.truncate(23 * SECTOR + 10);
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.read_file(&good, 1 << 20), Err(Error::Truncated));
}

#[test]
fn file_multi_extent_takes_the_name_from_the_last_record() {
    // SUSP 4: the entries of the last extent's record apply to the whole file.
    let dot = sp(0);
    let (first, last) = (nm(0, b"first"), nm(0, b"last"));
    let (mut img, want) = multi_volume([&first, &[], &last]);
    let root = common::dir_extent(&[
        common::rec_with(18, 2048, 2, &[0], 0, &dot),
        common::rec(18, 2048, 2, &[1]),
        common::rec_with(22, 2048, 0x80, b"BIG.;1", 0, &first),
        common::rec(21, 100, 0x80, b"BIG.;1"),
        common::rec_with(22, 904, 0, b"BIG.;1", 1, &last),
    ]);
    img[18 * SECTOR..19 * SECTOR].copy_from_slice(&root);
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.lookup("first"), Err(Error::NotFound));
    let f = iso.lookup("last").unwrap();
    assert_eq!(iso.read_file(&f, 1 << 20).unwrap(), want);
}

#[test]
#[ignore = "vd.datetime: not built (M3)"]
fn vd_datetime() {}

#[test]
#[ignore = "vd.text-fields: not built (M3)"]
fn vd_text_fields() {}

/// A boot record descriptor (ECMA-119 9.2, Table 2): every byte from BP 8 on is its own value, so a field
/// read from the wrong offset or of the wrong length shows.
fn boot_descriptor(version: u8, fill: u8) -> Vec<u8> {
    let mut d: Vec<u8> = (0..SECTOR).map(|i| (i as u8) ^ fill).collect();
    d[0] = 0;
    d[1..6].copy_from_slice(b"CD001");
    d[6] = version;
    d
}

#[test]
fn vd_boot_record() {
    // Boot records in the set before the primary descriptor and after it; sectors 16 and 18.
    let (first, second) = (boot_descriptor(1, 0x00), boot_descriptor(2, 0x5A));
    let mut img = volume();
    img.splice(16 * SECTOR..16 * SECTOR, first.clone());
    img.splice(18 * SECTOR..18 * SECTOR, second.clone());
    let iso = Iso::open(&img[..]).unwrap();
    let got = iso.boot_records().unwrap();
    assert_eq!(got.len(), 2);
    for (record, (sector, raw, version)) in got.iter().zip([(16, &first, 1), (18, &second, 2)]) {
        assert_eq!(record.sector, sector);
        assert_eq!(record.version, version);
        // BP 8 to 39, BP 40 to 71, BP 72 to 2 048.
        assert_eq!(record.boot_system_id[..], raw[7..39]);
        assert_eq!(record.boot_id[..], raw[39..71]);
        assert_eq!(record.system_use.len(), 1977);
        assert_eq!(record.system_use[..], raw[71..]);
    }
    // El Torito data is not parsed here: it is only bytes of the system use field.
    let mut boot = boot_descriptor(1, 0);
    boot[7..39].fill(b' ');
    boot[7..30].copy_from_slice(b"EL TORITO SPECIFICATION");
    boot[71..75].copy_from_slice(&21u32.to_le_bytes());
    let mut img = volume();
    img.splice(17 * SECTOR..17 * SECTOR, boot);
    let got = Iso::open(&img[..]).unwrap().boot_records().unwrap();
    assert_eq!(&got[0].boot_system_id[..23], b"EL TORITO SPECIFICATION");
    assert_eq!(got[0].system_use[..4], 21u32.to_le_bytes());
    // No boot record, no entry.
    assert_eq!(
        Iso::open(&volume()[..]).unwrap().boot_records().unwrap(),
        []
    );
}

#[test]
fn pt_read() {
    // The whole row end to end; the cases are in `tests/path_table.rs`.
    let v = common::tree_volume(&common::TREE, &[0, 1, 2, 3, 4], false);
    let iso = Iso::open(&v.img[..]).unwrap();
    let l = iso.path_table(PathTableOccurrence::L).unwrap().unwrap();
    let m = iso.path_table(PathTableOccurrence::M).unwrap().unwrap();
    assert_eq!(l, m);
    assert_eq!(l.len(), 5);
    assert_eq!(
        (l[3].identifier.as_slice(), l[3].extent, l[3].parent),
        (&b"CCC"[..], 21, 2)
    );
    assert_eq!(iso.check_path_tables().unwrap(), []);
}

#[test]
fn sysarea_read() {
    // Sixteen sectors, each a different byte, with the two bytes a master boot record ends in at 510.
    let mut img = volume();
    for (i, b) in img[..16 * SECTOR].iter_mut().enumerate() {
        *b = (i / SECTOR) as u8 + 1;
    }
    img[510] = 0x55;
    img[511] = 0xAA;
    let iso = Iso::open(&img[..]).unwrap();
    let area = iso.system_area().unwrap();
    // Exactly logical sectors 0 to 15: not sector 16, the first descriptor.
    assert_eq!(area.len(), 16 * SECTOR);
    assert_eq!(SYSTEM_AREA_BYTES, 16 * SECTOR);
    assert_eq!(SYSTEM_AREA_SECTORS, 16);
    assert_eq!(area[..], img[..16 * SECTOR]);
    assert_eq!(area[15 * SECTOR], 16);
    assert_eq!(area[16 * SECTOR - 1], 16);
    // Bytes, not a partition table: nothing in them is read.
    assert_eq!(area[510..512], [0x55, 0xAA]);
}

/// A source that holds the image except that reads of the system area fail.
struct Broken(Vec<u8>);

impl ByteSource for Broken {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        if offset < 16 * SECTOR as u64 {
            return Err(Error::Source);
        }
        self.0[..].read_at(offset, buf)
    }
}

#[test]
fn sysarea_read_failures_are_errors() {
    let iso = Iso::open(Broken(volume())).unwrap();
    assert_eq!(iso.system_area(), Err(Error::Source));
}

#[test]
#[ignore = "dir.ear: not built (M4)"]
fn dir_ear() {}

#[test]
#[ignore = "dir.xa: not built (M4)"]
fn dir_xa() {}

#[test]
#[ignore = "file.interleaved: not built (M4)"]
fn file_interleaved() {}

#[test]
#[ignore = "udf.bridge: not built (M4)"]
fn udf_bridge() {}
