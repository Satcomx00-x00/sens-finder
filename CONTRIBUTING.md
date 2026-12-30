# Contributing

Before opening a pull request:

```
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

**Text**: wrap every visible string in `tr("…")` or `trf("… {0}", &[…])` (the key is the French sentence) and add its
five translations to `locales/strings.json`. A test fails if one is missing.

**Games**: importers live in `src/games.rs`. Mark a new one `verified: false` until it has been checked on a real install,
and never write to a game file without a backup.

`SENSFINDER_SELFTEST=1` runs the test screen in a small window that does not grab the mouse.
