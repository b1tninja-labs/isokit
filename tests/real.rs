//! The `real.*` rows of `ROADMAP.md`, on owner-supplied images read from `ISOKIT_REAL_ISO` and never copied
//! into the repository. Each test is for one distribution, so run it by name:
//! `ISOKIT_REAL_ISO=<alpine-virt.iso> cargo test --test real real_alpine -- --ignored`.
//!
//! The kernel is only checked for its boot protocol signature: handing it to `vmlinuxkit::identify` needs
//! a dependency this crate does not take (ROADMAP D8). The El Torito catalog is `bootkit`'s: only its
//! presence where the boot record points is checked.

use isokit::{ByteSource, DescriptorKind, Iso, RockRidgeEntry};

/// The image named by `ISOKIT_REAL_ISO`.
fn image() -> Vec<u8> {
    let path = std::env::var("ISOKIT_REAL_ISO").expect("set ISOKIT_REAL_ISO");
    std::fs::read(path).unwrap()
}

/// Primary, boot record, supplementary, terminator, from sector 16; no UDF bridge.
fn descriptor_set<S: ByteSource>(iso: &Iso<S>) {
    let set: Vec<_> = iso
        .descriptors()
        .iter()
        .map(|d| (d.sector, d.kind))
        .collect();
    assert_eq!(
        set,
        [
            (16, DescriptorKind::Primary),
            (17, DescriptorKind::Boot),
            (18, DescriptorKind::Supplementary),
            (19, DescriptorKind::Terminator),
        ]
    );
    assert_eq!(iso.udf_bridge(), Ok(None));
}

/// The Rock Ridge listing of a directory named by `path`.
fn listing<S: ByteSource>(iso: &Iso<S>, path: &str) -> Vec<RockRidgeEntry> {
    let susp = iso.susp().unwrap().expect("no SUSP indicator");
    iso.rock_ridge_dir(susp, &iso.lookup(path).unwrap())
        .unwrap()
}

/// Every one of `names` is a Rock Ridge name in the directory, byte for byte.
fn has_names<S: ByteSource>(iso: &Iso<S>, path: &str, names: &[&str]) {
    let list = listing(iso, path);
    for name in names {
        assert!(
            list.iter()
                .any(|e| e.name.as_deref() == Some(name.as_bytes())),
            "{path}: no {name}"
        );
    }
}

/// The boot record (ECMA-119 9.2; El Torito 1.0 Figure 7) and, where its pointer at byte 71 leads, a
/// sector that starts like a catalog's validation entry (Figure 2). The catalog is not parsed.
fn el_torito<S: ByteSource>(iso: &Iso<S>) {
    let records = iso.boot_records().unwrap();
    assert_eq!(records.len(), 1);
    let boot = &records[0];
    assert_eq!((boot.sector, boot.version), (17, 1));
    assert!(boot.boot_system_id.starts_with(b"EL TORITO SPECIFICATION"));
    let mut raw = [0u8; 2048];
    iso.read_sector_at(boot.sector, 0, &mut raw).unwrap();
    assert_eq!(raw[71..], boot.system_use[..]);
    let catalog = u32::from_le_bytes(boot.system_use[..4].try_into().unwrap());
    let mut entry = [0u8; 32];
    iso.read_sector_at(catalog, 0, &mut entry).unwrap();
    assert_eq!((entry[0], entry[30], entry[31]), (1, 0x55, 0xAA));
}

/// The whole x86 kernel: as long as its record says, with `boot_flag` 0xAA55 at 0x1FE and the header
/// magic `HdrS` at 0x202 (Linux `Documentation/arch/x86/boot.rst`).
fn kernel<S: ByteSource>(iso: &Iso<S>, path: &str) {
    let record = iso.lookup(path).unwrap();
    let bytes = iso.read_file(&record, 64 << 20).unwrap();
    assert_eq!(bytes.len() as u64, record.size());
    assert!(bytes.len() > 1 << 20, "{path}: {} bytes", bytes.len());
    assert_eq!(bytes[0x1FE..0x200], [0x55, 0xAA]);
    assert_eq!(&bytes[0x202..0x206], b"HdrS");
}

#[test]
#[ignore = "real.alpine: needs the Alpine virt ISO in ISOKIT_REAL_ISO"]
fn real_alpine() {
    let bytes = image();
    let iso = Iso::open(&bytes[..]).unwrap();
    descriptor_set(&iso);
    has_names(&iso, "/", &[".alpine-release", "apks", "boot", "efi"]);
    has_names(&iso, "boot", &["initramfs-virt", "vmlinuz-virt"]);
    el_torito(&iso);
    kernel(&iso, "boot/vmlinuz-virt");
}

#[test]
#[ignore = "real.debian: needs a Debian installer ISO in ISOKIT_REAL_ISO"]
fn real_debian() {
    let bytes = image();
    let iso = Iso::open(&bytes[..]).unwrap();
    descriptor_set(&iso);
    // `win32-loader.ini` is longer than the ISO name can be, so only Rock Ridge finds it.
    has_names(
        &iso,
        "/",
        &["boot", "initrd.gz", "linux", "win32-loader.ini"],
    );
    el_torito(&iso);
    kernel(&iso, "linux");
}
