# Changelog

## Unreleased

### Added

- Add dracut-style module pipeline producing real initramfs images (2026-12-06, `5c0c00b`)
- Add persistent store and CLI over the component model (2026-12-06, `7919b4a`)

### Fixed

- enforce forbid(unsafe_code) with SPDX and replace dummy test with AAA tests (2026-12-19, `c1723fd`)

### Changed

- declare orphaned dracut module (module model) (2026-12-09, `04b8c98`)
- Replace item-store scaffold with backend-dispatch CLI (2026-12-08, `d919418`)
- Remove dracut CRUD stub; modules.rs builder is the real impl (2026-12-07, `0d8c87a`)
- Update wiki: Standardize format with AAA pattern, principles, architecture (2026-11-22, `0ec6a33`)
