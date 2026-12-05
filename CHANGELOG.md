# Changelog

## Unreleased (0.1.0, not published)

- Scaffold (2026-12-05) from `projecthub shells rust new isokit`; name free on crates.io that day.
- M0 (2026-12-05): `PLAN.md`, `ROADMAP.md` (35 rows, owner decisions D1 to D8), `docs/sources.md`.
- M1 (2026-12-05): `ByteSource`; the volume descriptor set and the primary volume descriptor (both-byte-order checks,
  block size, versions); directory records and directory walking; lookup by plain ISO name; `read_file_at` and
  `read_file` with caps and volume-space checks; the extended attribute record offset; hostile-input tests. 11 rows
  `[ok]`, 1 `[part]`, 23 ignored stubs.
- The `isokit` command (`info`, `ls`, `cat`) behind the `cli` feature; `cli.info` is `[ok]`; 22 ignored stubs remain.
- crates.io preparation: `repository`, keywords, categories, an `include` allow-list, `release.yml`, `docs/publishing.md`.
- The private GitHub repository <https://github.com/b1tninja-labs/isokit> was created and pushed on 2026-12-05 at the owner's
  word (the first attempt was refused by the session's permission classifier). Visibility is unchanged: private.
- Nothing is published; `publish = false`.
