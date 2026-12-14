//! Stubs for the open rows of `ROADMAP.md` named here; each is filled in when its row is built, never deleted.

mod common;

use common::{SECTOR, multi_volume, nm, sp};
use isokit::{Error, Iso};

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

#[test]
#[ignore = "vd.boot-record: not built (M3)"]
fn vd_boot_record() {}

#[test]
#[ignore = "pt.read: not built (M3)"]
fn pt_read() {}

#[test]
#[ignore = "sysarea.read: not built (M3)"]
fn sysarea_read() {}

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
