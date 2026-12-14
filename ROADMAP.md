# isokit roadmap: the obligation matrix and the open decisions

Written 2026-12-05 (M0), M1 built the same day. `isokit` is a Rust library crate: a read-only, sans-I/O reader for ISO
9660 / ECMA-119 volumes, built so a caller can open a bootable Linux ISO and take the kernel, initrd and boot catalog out
of it. `PLAN.md` holds the scope, `docs/sources.md` the source spine and its state. Rows are `Status | Obligation |
Anchor | Test`, the grammar `projecthub sync` reads for Rust projects; the row id leads the Obligation cell and the
milestone closes it. Every unbuilt row has an `#[ignore]` stub under `tests/` whose reason names the row id; stubs are
filled in when the row is built and never deleted. A row becomes `[ok]` only when its tests exist, pass, and were shown
to fail once when the behaviour was broken (mutation run, then reverted). Mutation run for the M1 rows on 2026-12-05: 28 single-line breaks of the reader in two runs. Two survivors
(`dir_bytes_after_the_first_zero_length_are_unused` and `dir_record_shorter_than_the_fixed_part_is_an_error_not_a_panic`
were written for them) now fail the suite; two more survive and are noted under the matrix.

Each Obligation carries one tag:

- `[parse]` reads a documented header or table. The source states the layout; the test is a hand-built image from it
  (`tests/common/mod.rs` writes volumes from ECMA-119 clauses 8, 9.4 and 10.1, independent of the reader).
- `[heuristic]` is a detection, not a parse.
- `[real input]` cannot be closed without a file the owner supplies (see "Real inputs needed").
- `[blocked]` waits for a source that is not in the corpus yet (`docs/sources.md`).
- `[policy]` is a local rule the text does not state (caps, seams).

## Milestones

| Milestone | Ends with | Rows |
|---|---|---|
| M0 | Sources found and recorded, roadmap written, owner decisions asked | none |
| M1 | Primary volume descriptor, directory records, path by name, bounded reads; hostile input never panics | `source.*`, `vd.scan`, `vd.pvd`, `vd.both-byte-order`, `vd.block-size`, `dir.record`, `dir.walk`, `path.lookup`, `file.read`, `file.ear-offset`, `hostile.*`, `cli.info` |
| M2 | What a bootable Linux ISO needs: Rock Ridge names, the bytes an El Torito parser needs, multi-extent files | `rrip.*`, `eltorito.*`, `file.multi-extent` |
| M3 | Joliet, the other descriptors, dates, path tables, the system area | `joliet.*`, `vd.supplementary`, `vd.datetime`, `vd.text-fields`, `vd.boot-record`, `pt.*`, `sysarea.*` |
| M4 | Rare structures and real ISOs | `dir.ear`, `dir.xa`, `file.interleaved`, `udf.bridge`, `real.*` |

M2 comes before Joliet because Linux ISOs name their kernel by its POSIX name (Rock Ridge) and boot through El Torito;
Joliet is mostly Windows media. That order is a reading of the task, not a measured fact about any image: R1 to R3 decide
it.

## Obligations

| Status | Obligation | Anchor | Test |
|---|---|---|---|
| [ok] | `source.seam`: [policy] The only way bytes enter the crate is a caller-supplied `ByteSource` (`len`, exact `read_at`; a slice implements it). The crate opens no file, runs no I/O and has no dependencies; `#![no_std]` with `alloc` (M1) | `../diskkit/PLAN.md` layering rule | doctest `ByteSource for [u8]`; `volume::vd_not_iso_is_an_error` |
| [ok] | `vd.scan`: [parse] Read the volume descriptor set from logical sector 16 to the terminator; list every descriptor with kind (boot, primary, supplementary or enhanced, partition, terminator, reserved) and version; each must carry `CD001`; a set without a primary descriptor, or with no terminator inside the 64-descriptor cap, is an error (M1) | ecma:119@5§7.7.2, §9.1.1 to §9.1.4, §9.3 | `volume::vd_scan_finds_descriptors`, `volume::vd_scan_lists_boot_and_supplementary_descriptors`, `volume::vd_not_iso_is_an_error`, `volume::vd_no_terminator_and_no_primary`, `volume::vd_set_without_a_terminator_is_an_error` |
| [ok] | `vd.pvd`: [parse] The primary volume descriptor fields of Table 4 that a reader needs: system and volume identifiers (raw), volume space size, volume set size, sequence number, logical block size, path table size and the four path table locations, the root directory record, and the file structure version; descriptor version and file structure version must be 1; the root record must be 34 bytes and a directory (M1) | ecma:119@5§9.4.1 (Table 4), §9.4.4, §9.4.19, §9.4.31 | `volume::vd_pvd_fields`, `volume::vd_version_and_structure_version_are_checked`, `volume::vd_root_record_must_be_a_34_byte_directory` |
| [ok] | `vd.both-byte-order`: [parse] Every both-byte-order field (16 and 32 bit) is read from both halves and the halves must agree, else a named error. Single-order path table locations are little-endian for type L and big-endian for type M (M1) | ecma:119@5§8.2.4, §8.3.4, §9.4.15, §9.4.17 | `volume::vd_both_byte_order_halves_must_agree`, `dir::dir_malformed_records_are_errors` |
| [ok] | `vd.block-size`: [parse] The logical block size must be 512, 1 024 or 2 048. The text allows 2^(n+9) not greater than the logical sector size; this reader fixes the sector at 2 048 (a CD-ROM image), so larger blocks are refused (local policy, recorded in `docs/sources.md`) (M1) | ecma:119@5§7.1.2, §7.2.2, §9.4.13 | `volume::vd_block_size_is_checked` |
| [ok] | `dir.record`: [parse] A directory record: LEN_DR, extended attribute length, extent, data length, recording date (seven raw bytes), file flags, unit size, gap size, volume sequence number, file identifier, and the system use field after the padding byte present when LEN_FI is even. A record shorter than 34 bytes, with an empty identifier, running past its sector or past itself is `BadRecord` (M1) | ecma:119@5§10.1.1 (Table 8), §10.1.2 to §10.1.14, §7.8.1.2 | `dir::dir_record_fields`, `dir::dir_system_use_and_padding_are_split_from_the_identifier`, `dir::dir_malformed_records_are_errors`, `dir::dir_record_shorter_than_the_fixed_part_is_an_error_not_a_panic` |
| [ok] | `dir.walk`: [parse] List a directory: records are read per 2 048-byte logical sector, a zero length byte means the rest of the sector is unused, the first two records are the directory itself (0x00) and its parent (0x01); a record never crosses a sector; a file passed as a directory, a directory over 16 MiB (local cap) and an extent outside the volume space are errors (M1) | ecma:119@5§7.8.1.2, §7.8.1.4, §7.8.2.3 | `dir::dir_walk_lists_dots_and_entries_in_order`, `dir::dir_walk_skips_zero_padding_between_sectors`, `dir::dir_bytes_after_the_first_zero_length_are_unused`, `dir::dir_read_of_a_file_or_an_oversized_or_escaping_directory_is_an_error` |
| [ok] | `path.lookup`: [parse] Find a file or directory by `/`-separated path from the root, by the plain ISO 9660 identifier: ASCII case-insensitive, with or without `;version`, with or without the dot of an empty extension; `.` and `..` components are refused; the 0x00 and 0x01 records never match; a miss is `NotFound`, never empty. Rock Ridge and Joliet names are their own rows (a lower-case Linux file name matches case-insensitively here only when the volume has no Rock Ridge names) (M1) | ecma:119@5§7.8.2.3, §8.5.1, §8.6.2, §10.3 | `path::path_lookup_finds_files_and_directories`, `path::path_names_match_ignoring_case_version_and_an_empty_extension`, `path::path_misses_are_errors_not_empty_results`, `path::path_dots_are_refused_and_the_dot_entries_are_not_names`, `path::path_a_directory_is_not_matched_with_a_version_suffix` |
| [ok] | `file.read`: [parse] Bounded reads of one file section: `read_file_at` fills a caller buffer and never reads past the data length (the zero fill of the last block is not file data); `read_file` refuses a file over the caller-supplied cap before allocating; an extent outside the volume space is `OutOfVolume` and one past the source is `Truncated`; a directory and an interleaved section are named errors, not wrong bytes (M1) | ecma:119@5§7.4.4.3, §7.4.5, §10.1.4, §10.1.5 | `file::file_read_returns_the_bytes`, `file::file_read_at_is_bounded_by_the_file_not_the_sector`, `file::file_read_over_the_cap_is_refused`, `file::file_extent_outside_the_volume_or_the_source_is_an_error`, `file::file_a_truncated_source_is_an_error`, `file::file_directories_and_unbuilt_modes_are_named_errors` |
| [ok] | `file.ear-offset`: [parse] File data starts after the extended attribute record: at block `extent + extended attribute length`. The record itself is not parsed (`dir.ear`) (M1) | ecma:119@5§7.4.4.2, §7.4.4.3, §10.1.3 | `file::file_data_starts_after_the_extended_attribute_record` |
| [ok] | `hostile.no-panic`: [policy] Truncation at every 7th length, four damage values at every byte of the descriptor, root, and one subdirectory sectors, noise, zeros and a self-referencing directory: open, walk and read return errors or data, never panic. The crate is `#![forbid(unsafe_code)]` and has no dependency (M1) | policy (AGENTS.md invariants) | `hostile::hostile_every_truncation_is_handled`, `hostile::hostile_every_byte_of_the_metadata_sectors_can_be_damaged`, `hostile::hostile_noise_and_zeros_are_not_volumes`, `hostile::hostile_a_directory_that_lists_itself_terminates` |
| [part] | `hostile.caps`: [policy] No length or count read from the volume sizes an allocation before it is checked against the volume space, the source length and a cap: directory 16 MiB, descriptor scan 64, file read by the caller. The pre-allocation source-length check is not mutation-detected (removing it still fails later at the read, after the allocation, and `unsafe` is forbidden so no counting allocator can prove it); the cap and volume-space checks are (M1) | policy | `dir::dir_read_of_a_file_or_an_oversized_or_escaping_directory_is_an_error`, `file::file_read_over_the_cap_is_refused`, `file::file_extent_outside_the_volume_or_the_source_is_an_error` |
| [part] | `rrip.susp`: [parse] System Use Sharing Protocol: find the `SP` indicator in the root `.` record (at byte 0, or 14 on a CD-ROM XA disc) and apply its skip count; walk a system use field; follow `CE` continuation areas (at most one per area; [policy] at most 8 areas and 8 KiB per record, inside the volume space and the source); stop at `ST`; ignore fewer than four trailing bytes and [policy] zero padding; a malformed entry is `BadSystemUse`. Not done: skipping entries behind an `ES` of an unrecognised extension, because the draft does not say whether sequence numbers start at 0 or 1; `ER` is not read (M2) | SUSP draft 1.12 §4, §4.1, §5.1, §5.3, §5.4 | `rockridge::susp_is_detected_by_the_indicator_only`, `rockridge::susp_is_found_after_the_cd_rom_xa_bytes`, `rockridge::susp_entries`, `rockridge::susp_continuation_areas`, `rockridge::susp_malformed_entries_are_errors`, `rockridge::susp_one_area_over_the_bound_is_refused` |
| [ok] | `rrip.names`: [parse] Rock Ridge alternate names: join the `NM` entries of a record (continued names, including across a continuation area) into the POSIX name; `lookup` matches it byte for byte before it falls back to the ISO name. [policy] A name that is empty, `.`, `..`, holds `/` or a zero byte, never ends, or is over 1 024 bytes is an error, so a name is always one safe path component; `NM` is read whenever `SP` is present, whatever `ER` says (M2) | RRIP draft 1.12 §4.1.4 (Table 4) | `rockridge::rrip_names`, `rockridge::rrip_an_exact_posix_name_beats_an_iso_match`, `rockridge::rrip_without_the_indicator_names_are_not_read`, `rockridge::rrip_bad_names_are_errors`, `rockridge::rrip_only_version_1_name_entries_are_read`, `rockridge::rrip_the_dot_records_have_no_alternate_name`, `rockridge::rrip_lookup_stops_at_the_first_posix_match`, `hostile::hostile_every_byte_of_the_system_use_fields_can_be_damaged` |
| [open] | `rrip.posix`: [parse] Rock Ridge file attributes: mode, link count, uid and gid, timestamps, device numbers (M2) | RRIP draft 1.12 §4.1.1, §4.1.2, §4.1.6 (on disk, not yet read for this row) | `rockridge::rrip_posix` (ignored stub) |
| [open] | `rrip.symlink`: [parse] Rock Ridge symbolic links: assemble the link target from its components; never follow one during `lookup` unless the caller asks, and bound the chain (M2) | RRIP draft 1.12 §4.1.3 (on disk, not yet read for this row) | `rockridge::rrip_symlink` (ignored stub) |
| [open] | `rrip.relocation`: [parse] Rock Ridge deep directory relocation (a hierarchy deeper than eight levels): child link, parent link and relocated marker; a loop is an error. Until built, the placeholder a `CL` entry marks is listed as an ordinary file (M2) | RRIP draft 1.12 §4.1.5 (on disk, not yet read for this row) | `rockridge::rrip_relocation` (ignored stub) |
| [ok] | `eltorito.catalog`: [policy] The boot catalog is parsed by `bootkit::eltorito`, not here (owner's question 2026-12-13; one parser in the stack). This crate lists the boot record with its sector (`vd.scan`) and reads the image by sector with `read_sector_at`, bounded by the source; the caller composes the two and neither crate depends on the other. Composed by hand on all three downloaded ISOs on 2026-12-13 (no test here links `bootkit`) (M2) | ecma:119@5§9.2; `../bootkit/ROADMAP.md` `eltorito.*` | `eltorito::eltorito_catalog`, `eltorito::eltorito_reads_outside_the_image_are_refused`, `eltorito::eltorito_the_reader_checks_the_length_itself` |
| [ok] | `eltorito.efi`: [policy] A boot image, EFI or BIOS, is addressed by sector and length and need not be a file of the tree: `read_sector_at` hands over its bytes, for `fatkit` when it is a FAT image; the platform ids are `bootkit`'s and `efikit`'s (M2) | ecma:119@5§9.2; `../bootkit/ROADMAP.md` `eltorito.section` | `eltorito::eltorito_efi` |
| [ok] | `file.multi-extent`: [parse] A file recorded as several directory records (flags bit 7 on all but the last) is one entry: `read_dir` joins consecutive records with the same identifier and associated bit, `size` sums them and reads run across the sections in order, each checked against the volume space and the source before any byte is read; this is how a file over 4 GiB is recorded (a data length is 32 bits). The entry's system use field is the last record's (SUSP §4). A chain with no final record, a directory marked multi-extent, and a section on another volume of the set ([policy]) are errors. Not tested on a real image: none of the three has such a file (M2) | ecma:119@5§7.5.1, §7.5.2, §10.1.5, §10.1.7, §10.2; SUSP draft 1.12 §4 | `misc::file_multi_extent`, `misc::file_multi_extent_records_must_end_in_a_final_record_of_the_same_file`, `misc::file_multi_extent_every_section_is_checked`, `misc::file_multi_extent_takes_the_name_from_the_last_record`, `hostile::hostile_every_byte_of_a_multi_extent_file_can_be_damaged` |
| [open] | `vd.datetime`: [parse] The 17-byte date and time of Table 5 (creation, modification, expiration, effective) and the 7-byte recording date of Table 9, with the all-zero "not specified" value and the offset in 15-minute steps; an out-of-range field is an error (M3) | ecma:119@5§9.4.27.2, §10.1.6 | `misc::vd_datetime` (ignored stub) |
| [open] | `vd.text-fields`: [parse] The a-character and d-character identifier fields (system, volume set, publisher, preparer, application, copyright, abstract, bibliographic): trim the space filler, reject a character outside the set only when asked (M3) | ecma:119@5§8.4, §9.4.6 to §9.4.26 | `misc::vd_text_fields` (ignored stub) |
| [open] | `vd.boot-record`: [parse] Expose the boot record descriptor generally: boot system identifier, boot identifier and the boot system use bytes (`bootkit` reads its own from the raw sector, `eltorito.catalog`) (M3) | ecma:119@5§9.2 | `misc::vd_boot_record` (ignored stub) |
| [open] | `vd.supplementary`: [parse] Supplementary and enhanced volume descriptors: type 2, version 1 or 2, volume flags, escape sequences, their own root record and path tables (M3) | ecma:119@5§9.5 | `joliet::vd_supplementary` (ignored stub) |
| [open] | `joliet.detect`: [parse] A supplementary descriptor whose escape sequences select UCS-2 is a Joliet tree; identify which of the three levels. The Joliet text is Annex C of ECMA-119 5th ("a faithful copy of Microsoft's Joliet Specification"); the escape sequence values are read from it, not from memory (M3) | ecma:119@5§15.5.3¶20 (Annex C); Joliet Specification 1995, unread | `joliet::joliet_detect` (ignored stub) |
| [open] | `joliet.names`: [parse] Joliet identifiers are big-endian UCS-2: `lookup` over the Joliet tree with the same bounds, names decoded to `String` with unpaired surrogates an error; prefer Rock Ridge names, then Joliet, then ISO, as the caller chooses (M3) | Annex C and the Joliet Specification, unread | `joliet::joliet_names` (ignored stub) |
| [open] | `pt.read`: [parse] Read the path table (type L and M, 10.4): records, parent numbers, and the check against the directory tree; a mismatch is reported, not repaired. Not needed for lookup, which walks directories (M3) | ecma:119@5§7.9, §10.4 | `misc::pt_read` (ignored stub) |
| [open] | `sysarea.read`: [parse] Hand the 16 system-area sectors (logical sectors 0 to 15) to the caller as bytes, so `diskkit` can probe a hybrid image's partition table; this crate does not parse an MBR or GPT (M3) | ecma:119@5§7.2.1 | `misc::sysarea_read` (ignored stub) |
| [open] | `dir.ear`: [parse] The extended attribute record of 10.5: owner, group, permissions, dates, record format; read when a record has a nonzero length and the flags say it is present (M4) | ecma:119@5§10.5 | `misc::dir_ear` (ignored stub) |
| [open] | `dir.xa`: [blocked] CD-ROM XA system use extension in directory records (the text names it in a note to 8.5.1 and cites it as reference [3]); blocked until that reference is located (M4) | ecma:119@5§8.5.1 NOTE, §3 | `misc::dir_xa` (ignored stub) |
| [open] | `file.interleaved`: [parse] Interleaved file sections (file unit size and gap size, 7.4.3). Currently the named error `Interleaved`; to be built only if a real volume needs it (M4) | ecma:119@5§7.4.3 | `misc::file_interleaved` (ignored stub) |
| [open] | `udf.bridge`: [heuristic] Detect, never parse, a UDF bridge: ECMA-167 recognition structures after the ISO descriptor set (as a Windows installation image has). Reported as a flag for `udfvol`; owner decision D5 (M4) | ECMA-167 (in `D:\reference\ecma\167-3`) | `misc::udf_bridge` (ignored stub) |
| [open] | `real.alpine`: [real input] Open the Alpine virt ISO (R1): descriptor set, root listing, a Rock Ridge name, the El Torito catalog, and the kernel file pulled out and handed to `vmlinuxkit::identify` (M4) | `ISOKIT_REAL_ISO` (owner-supplied, never committed) | `real::real_alpine` (ignored stub) |
| [open] | `real.debian`: [real input] Open the Debian mini.iso (R2) and netinst (R3): the same checks, and whether the images carry Rock Ridge, Joliet and El Torito (not read: unconfirmed) (M4) | `ISOKIT_REAL_ISO` | `real::real_debian` (ignored stub) |
| [ok] | `cli.info`: [parse] The `isokit` command behind the `cli` feature (`cargo install isokit --features cli`): `info`, `ls`, `cat` over an image file; hand-rolled arguments, positioned reads through a file-backed `ByteSource`, `cat` streams 64 KiB at a time, nothing is written but standard output, exit status 0, 1 (bad image or path) or 2 (usage). No dependencies (M1) | vmlinuxkit `cli/` as the model | `cli::cli_info_ls_cat`, `cli::cli_errors_have_exit_codes` (the exit-code check was shown to fail with the code broken) |

Survivors of the M1 mutation run, kept honest: (1) removing the source-length check in `data_range` still fails every
test, because `read_at` returns `Truncated` afterwards; only the order (allocation first) differs, which no test can see
while `unsafe` is forbidden (no counting allocator); (2) `offset >= length` to `offset > length` in `read_file_at` is an
equivalent mutant (a read of zero bytes returns zero either way).

## Owner decisions

| # | Decision | Recommended |
|---|---|---|
| D1 | The byte-source trait: defined here (as `vhdkit` did) or the one `diskkit` will own | Here, same shape (`len`, exact `read_at`); a `diskkit` adapter later, behind a feature there, so `isokit` stays dependency-free |
| D2 | **Answered yes 2026-12-05; fetched, see `docs/sources.md`.** May an agent fetch the four third-party documents (SUSP 1.12, Rock Ridge 1.12, El Torito 1.0, the Joliet Specification) from the URLs in `docs/sources.md`? Their copies are unofficial mirrors | Yes, into `D:\reference` (not this repository), then record size and sha256 in `docs/sources.md`; M2 cannot start without them |
| D3 | Name matching: ISO names case-insensitively with the version stripped (built), Rock Ridge names case-sensitively | As built; the caller can ask for exact |
| D4 | Interleaved sections (`file.interleaved`): build or leave as a named error | Named error until a real volume needs it |
| D5 | UDF bridge images (a Windows installation ISO): detect and report only, `udfvol` reads UDF | Report only |
| D6 | A command-line front end (`cli.info`) | Done 2026-12-05 as a `cli` feature of this crate (the owner asked for CLIs that make the libraries tools), not a second package |
| D7 | The GitHub repository `b1tninja-labs/isokit` | Done 2026-12-05: created private and pushed at the owner's word. Making it public is a separate decision |
| D8 | Whether `vmlinuxkit` should depend on `isokit` to take a kernel out of an ISO, or the caller composes them | The caller composes them; neither crate depends on the other |

## Real inputs needed from the owner

None were downloaded. Each is a file the owner supplies, read by an ignored test through `ISOKIT_REAL_ISO=<path>`, never
copied into this repository. The sizes and sources are from `vmlinuxkit/docs/inputs.md` section 5 (read 2026-12-05, not
edited); whether each image carries Rock Ridge, Joliet or El Torito is not known.

| Id | Input | Closes |
|---|---|---|
| R1 | Alpine 3.25.0 virt x86_64 ISO (68 MB), <https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/>, with its `.sha256` | `real.alpine`, and whether `rrip.*` and `eltorito.*` are needed for it |
| R2 | Debian installer `mini.iso` amd64 (64 MB), <https://deb.debian.org/debian/dists/stable/main/installer-amd64/current/images/netboot/> | `real.debian` |
| R3 | Debian 13.8 netinst (758 MB), <https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/>, with `SHA256SUMS` | `real.debian`, a hybrid image |
| R1a | Tiny Core `Core-17.1.iso` (20 658 176 bytes) and `CorePure64-17.1.iso` (26 294 272), <http://tinycorelinux.net/17.x/>, `.md5.txt` beside each; the smallest candidates, format not stated by the distro | a second, differently built image for `real.*` |
| R4 | One ISO with a UDF bridge (a Windows installation image) | `udf.bridge` |
| R5 | One ISO with Joliet and no Rock Ridge | `joliet.*` |

The mirror session listed 19 candidate ISOs (sizes from HEAD requests, 2026-12-06; nothing downloaded; format claims come from
build scripts, not from images): `D:\temp\claude\mirrortrust-isos.md`. Alpine's `mkimg.base.sh` is said to build with Joliet and
Rock Ridge and, with syslinux present, a BIOS El Torito boot and an EFI hybrid, so Alpine virt (71 303 168 bytes x86_64,
106 803 200 aarch64) is the best first image for `rrip.*` and `eltorito.*`. No Joliet-only or UDF-bridge ISO was found (R4 and R5
stay open).

**Downloaded 2026-12-06 (owner approved), kept in `D:\reference\isokit-isos\`, never in the repository.** All checksums matched the
published ones: `alpine-virt-3.25.0-x86_64.iso` (71 303 168 bytes, sha256 `185c413aa9120a3a44caa6a63f8591fd4780f20a551fd3f9a7c96851f3c83360`,
from `dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/`), `Core-17.1.iso` (20 658 176, md5
`8d5efae4cbf4ba463fa012d29e58918e`, from `tinycorelinux.net/17.x/x86/release/`), `debian-mini-amd64.iso` (67 108 864, sha256
`d69ef04351f88be12f06a226a5b798d561ad4fa317e4ec74f4cce6a621ff9b1e`, checked against `installer-amd64/current/images/SHA256SUMS`, entry
`./netboot/mini.iso`). First look with the M1 command (`isokit info` and `ls`): all three open; each descriptor set is primary,
boot record, supplementary, terminator (so each has a boot record and a second tree, by kind and version only; their contents are
not yet read); the root of Alpine and Debian lists upper-case ISO names (`BOOT`, `EFI`, `ADDRK.CFG;1`), the root of Tiny Core
lists only `BOOT`. R1, R2 and R1a are therefore supplied; they close `real.alpine` and `real.debian` only when those tests are written.
