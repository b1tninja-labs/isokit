//! The `udf.bridge` row of `ROADMAP.md`, on volumes built from ECMA-167 Part 2 clauses 8 and 9 and Part 3
//! clause 9.1. No real UDF bridge image is available (R4).

mod common;

use common::{SECTOR, pvd, rec, terminator, volume};
use isokit::{ByteSource, Error, Iso, NsrIdentifier, UdfBridge};

/// One recognition descriptor: structure type, standard identifier, structure version.
fn vsd(kind: u8, id: &[u8], version: u8) -> Vec<u8> {
    let mut d = vec![0u8; SECTOR];
    d[0] = kind;
    d[1..6].copy_from_slice(id);
    d[6] = version;
    d
}

fn own(id: &[u8]) -> Vec<u8> {
    vsd(0, id, 1)
}

/// The system area, a primary descriptor (16), a terminator (17) and `after` from sector 18.
fn image(after: &[Vec<u8>]) -> Vec<u8> {
    let mut img = vec![0u8; 16 * SECTOR];
    img.extend(pvd(24, &rec(18, 2048, 2, &[0])));
    img.extend(terminator());
    for d in after {
        img.extend_from_slice(d);
    }
    img
}

fn found(after: &[Vec<u8>]) -> Option<UdfBridge> {
    Iso::open(&image(after)[..]).unwrap().udf_bridge().unwrap()
}

fn at(nsr: NsrIdentifier, sector: u32) -> UdfBridge {
    UdfBridge { nsr, sector }
}

#[test]
fn udf_bridge_either_nsr_identifier() {
    let area = |id| [own(b"BEA01"), own(id), own(b"TEA01")];
    assert_eq!(found(&area(b"NSR02")), Some(at(NsrIdentifier::Nsr02, 19)));
    assert_eq!(found(&area(b"NSR03")), Some(at(NsrIdentifier::Nsr03, 19)));
    assert_eq!(found(&area(b"NSR04")), None);
}

#[test]
fn udf_bridge_other_descriptors_may_come_first() {
    let nsr = own(b"NSR03");
    let want = |sector| Some(at(NsrIdentifier::Nsr03, sector));
    // A further ISO terminator, before the extended area or inside it.
    let t = terminator();
    assert_eq!(found(&[t.clone(), own(b"BEA01"), nsr.clone()]), want(20));
    assert_eq!(found(&[own(b"BEA01"), t, nsr.clone()]), want(20));
    for id in [b"BOOT2", b"CDW02"] {
        assert_eq!(found(&[own(b"BEA01"), own(id), nsr.clone()]), want(20));
        // Outside an extended area they end the sequence.
        assert_eq!(found(&[own(id), own(b"BEA01"), nsr.clone()]), None);
    }
    // A second extended area.
    let two = [own(b"BEA01"), own(b"TEA01"), own(b"BEA01"), nsr];
    assert_eq!(found(&two), want(21));
}

#[test]
fn udf_bridge_an_nsr_descriptor_counts_only_inside_an_extended_area() {
    for id in [b"NSR02", b"NSR03"] {
        assert_eq!(found(&[own(id)]), None);
        assert_eq!(found(&[own(b"BEA01"), own(b"TEA01"), own(id)]), None);
    }
}

#[test]
fn udf_bridge_the_first_invalid_descriptor_ends_the_sequence() {
    let (bea, tea) = (own(b"BEA01"), own(b"TEA01"));
    for id in [b"NSR02", b"NSR03"] {
        let gap = vec![0u8; SECTOR];
        assert_eq!(found(&[bea.clone(), gap, own(id)]), None);
        // A wrong structure type or version.
        for (kind, version) in [(1, 1), (0, 0), (0, 2)] {
            assert_eq!(found(&[bea.clone(), vsd(kind, id, version)]), None);
            let bad_bea = vsd(kind, b"BEA01", version);
            assert_eq!(found(&[bea.clone(), bad_bea, own(id)]), None);
            assert_eq!(found(&[vsd(kind, b"BEA01", version), own(id)]), None);
            let bad_end = vsd(kind, b"TEA01", version);
            assert_eq!(found(&[bea.clone(), bad_end, own(id)]), None);
            assert_eq!(
                found(&[
                    bea.clone(),
                    tea.clone(),
                    vsd(kind, b"TEA01", version),
                    bea.clone(),
                    own(id)
                ]),
                None
            );
        }
    }
}

#[test]
fn udf_bridge_an_ordinary_volume_has_none() {
    let img = volume();
    assert_eq!(Iso::open(&img[..]).unwrap().udf_bridge(), Ok(None));
    assert_eq!(found(&[]), None);
    assert_eq!(found(&[own(b"BEA01")]), None);
}

#[test]
fn udf_bridge_at_most_64_sectors_are_read() {
    let with = |fill: usize| {
        let mut after = vec![own(b"BEA01")];
        after.resize(1 + fill, own(b"BOOT2"));
        after.push(own(b"NSR03"));
        found(&after)
    };
    assert_eq!(with(62), Some(at(NsrIdentifier::Nsr03, 81)));
    assert_eq!(with(63), None);
}

/// Fails every read at or past sector 18, though it says it holds it.
struct Broken<'a>(&'a [u8]);

impl ByteSource for Broken<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        if offset >= 18 * SECTOR as u64 {
            return Err(Error::Source);
        }
        ByteSource::read_at(self.0, offset, buf)
    }
}

#[test]
fn udf_bridge_a_failing_source_is_an_error_not_a_miss() {
    let img = image(&[own(b"BEA01"), own(b"NSR03")]);
    let iso = Iso::open(Broken(&img)).unwrap();
    assert_eq!(iso.udf_bridge(), Err(Error::Source));
}
