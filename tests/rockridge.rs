//! Stubs for the open rows of `ROADMAP.md` named here; each is filled in when its row is built, never deleted.

#![allow(clippy::cast_possible_truncation)]

mod common;

use common::{SECTOR, ce, nm, sp, sue, susp_volume, volume};
use isokit::{Error, Iso, MAX_CONTINUATIONS, MAX_NAME_BYTES};

fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.concat()
}

/// The entries of the record named by ISO name `A` on a volume whose only file has `su`.
fn entries_of(skip: u8, su: Vec<u8>, area: &[u8]) -> Result<Vec<[u8; 2]>, Error> {
    let img = susp_volume(skip, &[(b"A.;1", su)], area);
    let iso = Iso::open(&img[..]).unwrap();
    let susp = iso.susp().unwrap().unwrap();
    let rec = iso.read_dir(iso.root()).unwrap().pop().unwrap();
    Ok(iso
        .system_use_entries(susp, &rec)?
        .iter()
        .map(|e| e.signature)
        .collect())
}

fn name_of(su: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
    let img = susp_volume(0, &[(b"A.;1", su)], &[]);
    let iso = Iso::open(&img[..]).unwrap();
    let susp = iso.susp().unwrap().unwrap();
    let rec = iso.read_dir(iso.root()).unwrap().pop().unwrap();
    iso.alternate_name(susp, &rec)
}

#[test]
fn susp_is_detected_by_the_indicator_only() {
    let plain = volume();
    assert_eq!(Iso::open(&plain[..]).unwrap().susp(), Ok(None));
    let img = susp_volume(3, &[], &[]);
    assert_eq!(
        Iso::open(&img[..]).unwrap().susp().unwrap().unwrap().skip,
        3
    );
    // A wrong check byte is not the indicator.
    let mut bad = img.clone();
    let at = 18 * SECTOR + 34;
    assert_eq!(&bad[at..at + 2], b"SP");
    bad[at + 4] = 0;
    assert_eq!(Iso::open(&bad[..]).unwrap().susp(), Ok(None));
}

#[test]
fn susp_is_found_after_the_cd_rom_xa_bytes() {
    let mut su = vec![0x11; 14];
    su.extend(sp(14));
    let mut img = volume();
    let root = common::dir_extent(&[
        common::rec_with(18, 2048, 2, &[0], 0, &su),
        common::rec(18, 2048, 2, &[1]),
        common::rec_with(
            20,
            6,
            0,
            b"A.;1",
            0,
            &cat(&[vec![0x22; 14], nm(0, b"posix")]),
        ),
    ]);
    img[18 * SECTOR..19 * SECTOR].copy_from_slice(&root);
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.susp().unwrap().unwrap().skip, 14);
    assert_eq!(iso.lookup("posix").unwrap().identifier, b"A.;1");
    // The root's own `.` entries start where `SP` does, not after the skip.
    let dot = iso.read_dir(iso.root()).unwrap().remove(0);
    let e = iso
        .system_use_entries(iso.susp().unwrap().unwrap(), &dot)
        .unwrap();
    assert_eq!(e[0].signature, *b"SP");
}

#[test]
fn susp_entries() {
    let pd = sue(*b"PD", &[0; 3]);
    // Skipped bytes are not entries.
    let su = cat(&[vec![0xAA; 5], pd.clone()]);
    assert_eq!(entries_of(5, su, &[]), Ok(vec![*b"PD"]));
    // `ST` ends the area; what follows is not read.
    let su = cat(&[pd.clone(), sue(*b"ST", &[]), sue(*b"ZZ", &[])]);
    assert_eq!(entries_of(0, su, &[]), Ok(vec![*b"PD"]));
    // Fewer than four trailing bytes, and zero padding, are ignored.
    assert_eq!(
        entries_of(0, cat(&[pd.clone(), vec![9, 9, 9]]), &[]),
        Ok(vec![*b"PD"])
    );
    assert_eq!(
        entries_of(0, cat(&[pd.clone(), vec![0; 8]]), &[]),
        Ok(vec![*b"PD"])
    );
    // A skip past the field leaves nothing.
    assert_eq!(entries_of(200, pd, &[]), Ok(vec![]));
}

#[test]
fn susp_continuation_areas() {
    // The area at block 23, offset 100, is read after the rest of the current field.
    let second = sue(*b"BB", &[]);
    let mut area = vec![0u8; 100];
    area.extend(&second);
    let su = cat(&[ce(23, 100, second.len() as u32), sue(*b"AA", &[])]);
    assert_eq!(entries_of(0, su, &area), Ok(vec![*b"AA", *b"BB"]));
    // A chain that points at itself stops at the bound.
    let loop_area = ce(23, 0, 28);
    let got = entries_of(0, ce(23, 0, 28), &loop_area);
    assert_eq!(got, Err(Error::TooLarge));
    // Exactly the bound is allowed.
    let mut chain = Vec::new();
    for i in 1..MAX_CONTINUATIONS {
        chain.extend(ce(23, (28 * i) as u32, 28));
    }
    chain.extend(sue(*b"CC", &[0; 24]));
    assert_eq!(entries_of(0, ce(23, 0, 28), &chain), Ok(vec![*b"CC"]));
}

#[test]
fn susp_malformed_entries_are_errors() {
    let bad = |su: Vec<u8>| entries_of(0, su, &[]);
    let is_bad = |r: Result<Vec<[u8; 2]>, Error>| matches!(r, Err(Error::BadSystemUse(_)));
    assert!(is_bad(bad(vec![b'A', b'A', 3, 1])));
    assert!(is_bad(bad(vec![b'A', b'A', 9, 1])));
    assert!(is_bad(bad(cat(&[ce(23, 0, 0), ce(23, 0, 0)]))));
    let mut short = ce(23, 0, 0);
    short[2] = 27;
    assert!(is_bad(bad(short)));
    let mut version = ce(23, 0, 0);
    version[3] = 2;
    assert!(is_bad(bad(version)));
    let mut halves = ce(23, 0, 0);
    halves[4] ^= 1;
    assert_eq!(bad(halves), Err(Error::BothByteOrder("CE block")));
    assert_eq!(bad(ce(24, 0, 1)), Err(Error::OutOfVolume));
    assert_eq!(bad(ce(23, 0, 9000)), Err(Error::TooLarge));
    assert_eq!(bad(ce(u32::MAX, u32::MAX, 4)), Err(Error::OutOfVolume));
}

#[test]
fn rrip_names() {
    let img = susp_volume(
        0,
        &[
            (
                b"VMLINUZ_.;1",
                cat(&[nm(1, b"vmlinuz-"), nm(0, b"6.12.0-virt")]),
            ),
            (b"PLAIN.;1", Vec::new()),
        ],
        &[],
    );
    let iso = Iso::open(&img[..]).unwrap();
    let by_posix = iso.lookup("vmlinuz-6.12.0-virt").unwrap();
    assert_eq!(by_posix.identifier, b"VMLINUZ_.;1");
    // POSIX names are exact; ISO names still work, in any case.
    assert_eq!(iso.lookup("VMLINUZ-6.12.0-virt"), Err(Error::NotFound));
    assert_eq!(iso.lookup("vmlinuz_").unwrap(), by_posix);
    assert_eq!(iso.lookup("plain").unwrap().identifier, b"PLAIN.;1");
    assert_eq!(name_of(Vec::new()), Ok(None));
    // `CURRENT`, `PARENT` and the host-name bit carry no name.
    for flags in [2, 4, 0x20] {
        assert_eq!(name_of(nm(flags, b"")), Ok(None), "{flags}");
    }
    // A later entry after the name ended is not appended.
    assert_eq!(
        name_of(cat(&[nm(0, b"one"), nm(0, b"two")])),
        Ok(Some(b"one".to_vec()))
    );
    // A name continued into a continuation area.
    let tail = nm(0, b"tail");
    let img = susp_volume(
        0,
        &[(
            b"A.;1",
            cat(&[nm(1, b"head-"), ce(23, 0, tail.len() as u32)]),
        )],
        &tail,
    );
    assert!(Iso::open(&img[..]).unwrap().lookup("head-tail").is_ok());
}

#[test]
fn rrip_an_exact_posix_name_beats_an_iso_match() {
    let img = susp_volume(
        0,
        &[
            (b"VMLINUZ.;1", nm(0, b"vmlinuz-old")),
            (b"VMLINUZ0.;1", nm(0, b"vmlinuz")),
        ],
        &[],
    );
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.lookup("vmlinuz").unwrap().identifier, b"VMLINUZ0.;1");
    assert_eq!(iso.lookup("VMLINUZ").unwrap().identifier, b"VMLINUZ.;1");
}

#[test]
fn rrip_without_the_indicator_names_are_not_read() {
    let mut img = susp_volume(0, &[(b"A.;1", nm(0, b"posix"))], &[]);
    img[18 * SECTOR + 34] = b'X';
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.lookup("posix"), Err(Error::NotFound));
    assert!(iso.lookup("a").is_ok());
}

#[test]
fn rrip_bad_names_are_errors() {
    let is_bad = |r: Result<Option<Vec<u8>>, Error>| matches!(r, Err(Error::BadSystemUse(_)));
    for name in [&b""[..], b".", b"..", b"a/b", b"a\0b"] {
        assert!(is_bad(name_of(nm(0, name))), "{name:?}");
    }
    assert!(is_bad(name_of(nm(1, b"never-ends"))));
    assert!(is_bad(name_of(cat(&[nm(1, b"a"), nm(2, b"")]))));
    assert!(is_bad(name_of(sue(*b"NM", &[]))));
    // The length bound holds across entries, which needs a continuation area to reach.
    let mut area = Vec::new();
    for _ in 0..5 {
        area.extend(nm(1, &[b'x'; 250]));
    }
    area.extend(nm(0, b"end"));
    assert!(area.len() > MAX_NAME_BYTES);
    let img = susp_volume(0, &[(b"A.;1", ce(23, 0, area.len() as u32))], &area);
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.lookup("nothing"), Err(Error::TooLarge));
}

#[test]
#[ignore = "rrip.posix: not built (M2)"]
fn rrip_posix() {}

#[test]
#[ignore = "rrip.symlink: not built (M2)"]
fn rrip_symlink() {}

#[test]
#[ignore = "rrip.relocation: not built (M2)"]
fn rrip_relocation() {}

#[test]
fn rrip_only_version_1_name_entries_are_read() {
    for version in [0u8, 2] {
        let mut su = nm(0, b"posix");
        su[3] = version;
        assert_eq!(name_of(su), Ok(None), "{version}");
    }
}

#[test]
fn susp_one_area_over_the_bound_is_refused() {
    let mut chain = Vec::new();
    for i in 1..=MAX_CONTINUATIONS {
        chain.extend(ce(23, (28 * i) as u32, 28));
    }
    chain.extend(sue(*b"CC", &[0; 24]));
    assert_eq!(entries_of(0, ce(23, 0, 28), &chain), Err(Error::TooLarge));
}

#[test]
fn rrip_the_dot_records_have_no_alternate_name() {
    let mut img = susp_volume(0, &[], &[]);
    let root = common::dir_extent(&[
        common::rec_with(18, 2048, 2, &[0], 0, &cat(&[sp(5), nm(0, b"x")])),
        common::rec_with(18, 2048, 2, &[1], 0, &cat(&[vec![0; 5], nm(0, b"y")])),
    ]);
    img[18 * SECTOR..19 * SECTOR].copy_from_slice(&root);
    let iso = Iso::open(&img[..]).unwrap();
    let susp = iso.susp().unwrap().unwrap();
    let records = iso.read_dir(iso.root()).unwrap();
    for r in &records {
        assert_eq!(iso.alternate_name(susp, r), Ok(None));
    }
    // The root's `.` is not skipped: its entries start at `SP`, whatever the skip count.
    let e = iso.system_use_entries(susp, &records[0]).unwrap();
    assert_eq!(e[0].signature, *b"SP");
}

#[test]
fn rrip_lookup_stops_at_the_first_posix_match() {
    let img = susp_volume(
        0,
        &[(b"A.;1", nm(0, b"first")), (b"B.;1", nm(0, b"a/b"))],
        &[],
    );
    let iso = Iso::open(&img[..]).unwrap();
    assert_eq!(iso.lookup("first").unwrap().identifier, b"A.;1");
    assert!(iso.lookup("second").is_err());
}
