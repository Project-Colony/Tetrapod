# Where this crate comes from

A copy of `packages/core` of <https://github.com/localsend/localsend>, the Rust
core of the LocalSend app, at tag `v1.19.1`
(commit `e81861cbb444a423a86262b2731c917ba7ed2eaf`). It is not published on
crates.io: the crate named `localsend` there is another project.

LocalSend is under the Apache License 2.0, in [LICENSE](LICENSE), and so is this
folder. The rest of Tetrapod is GPL-3.0-or-later. Tetrapod is a separate project
from LocalSend and is not endorsed by it.

## Changes

- Removed: `src/webrtc/` (transfers over the Internet), with `src/crypto/token.rs`
  and `src/util/time.rs`, which only it used, and `examples/`. Their three
  `pub mod` lines are gone from `src/lib.rs`, `src/crypto/mod.rs` and
  `src/util/mod.rs`.
- `src/crypto/cert.rs`, one line: the random numbers for a new key come from
  `rand::rng()`, as rsa 0.10 requires. Upstream uses rsa 0.9, which has an open
  advisory (RUSTSEC-2023-0071).
- `src/http/client/v2.rs`, one line removed: the client without a certificate no
  longer accepts invalid ones. Tetrapod only uses it over plain HTTP, to learn
  whether a device has its encryption switched off, and the tests of the core
  pass without that line.
- `Cargo.toml` is rewritten: current versions, the WebRTC dependencies and
  features removed, `http2` and `charset` left out of reqwest because the client
  speaks HTTP/1.1 and reads UTF-8. The library is still called `localsend`.

Everything else is byte for byte what upstream published, tests included.

## Advisories

Every advisory published by LocalSend and read for this copy.
`.github/workflows/upstream.yml` opens an issue for one that is missing here, and
for a release newer than the version in `Cargo.toml`.

| Advisory | Here |
|---|---|
| GHSA-w25f-p33v-mqf4 | signaling server, not copied |
| GHSA-8873-jx33-49rq | fixed in 1.19.1 |
| GHSA-g5c4-q232-hhq8 | in the app; Tetrapod pins the certificate before it sends |
| GHSA-hxmj-fjxh-v795 | fixed in 1.19.0; Tetrapod never turns web sharing on |
| GHSA-53x4-9v7p-v8cg | in the command line; Tetrapod cleans remote names in `engine/clean.rs` |
| GHSA-g8j5-p8c8-3chp | in the app; Tetrapod hands no received name to a shell |
| GHSA-34v6-52hh-x4r4 | fixed in 1.18.0 |
| GHSA-424h-5f6m-x63f | fixed in 1.18.0 |
| GHSA-7f73-vp29-vq5m | Windows installer of the app, not copied |
| GHSA-f7jp-p6j4-3522 | in the app; Tetrapod cleans received paths in `engine/names.rs` |

## Moving to a newer release

```bash
git clone --depth 1 --branch v<new> https://github.com/localsend/localsend
diff -r localsend/packages/core/src crates/tetrapod-localsend/src
diff -r localsend/packages/core/tests crates/tetrapod-localsend/tests
```

Copy `src`, `tests` and `assets` over, make the changes listed above again, set
`version` in this crate's `Cargo.toml` and in `crates/tetrapod/Cargo.toml`, add
the new advisories to the table, then run `cargo test`.
