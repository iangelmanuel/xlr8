## Summary

<!-- Briefly describe what this PR changes and why. -->

## Related Issue / Spec

<!-- Link any related issue (`Closes #123`) or spec (`specs/NN-slug.md`). -->

## Verification

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test` passes
- [ ] `cargo build --release` succeeds
- [ ] Benchmarks re-run with no regressions (if rendering, PTY I/O, editor, or session paths changed)
- [ ] Documentation / `CHANGELOG.md` updated (if user-facing behavior changed)
- [ ] `THIRD_PARTY_LICENSES.md` regenerated via `python scripts/gen_third_party_licenses.py` (if dependencies or assets changed)
