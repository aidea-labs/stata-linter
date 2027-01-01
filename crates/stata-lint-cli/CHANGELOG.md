# Changelog

## [0.2.0](https://github.com/aidea-labs/stata-linter/compare/stata-lint-cli-v0.1.0...stata-lint-cli-v0.2.0) (2027-01-01)


### ⚠ BREAKING CHANGES

* **release:** stata-syntax adds the public PrefixKind::Simulate variant; stata-lint exposes its Span type and stata-fmt exposes stata-lint types. Release the coordinated workspace as 0.2.0 rather than silently changing public dependency type identities in a patch release.

### Documentation

* **release:** document the coordinated pre-major API change ([#7](https://github.com/aidea-labs/stata-linter/issues/7)) ([c6d1092](https://github.com/aidea-labs/stata-linter/commit/c6d109286c2bb8ae9a20219dd904a13f21abd649))


### Dependencies

* The following workspace dependencies were updated
  * dependencies
    * stata-fmt bumped from 0.1.0 to 0.2.0
    * stata-lint bumped from 0.1.0 to 0.2.0

## 0.1.0 (2026-12-31)


### Features

* **cli:** add a read-only lint command ([916c7ee](https://github.com/aidea-labs/stata-linter/commit/916c7eead7557b6c6b8a4eade3bba31ccb52383d))
* **cli:** add recursive formatting and dry-run previews ([cb11c5b](https://github.com/aidea-labs/stata-linter/commit/cb11c5b8d1b80622c7e5465fa76c210d7f255f2d))
* **cli:** bootstrap stata-linter with clap ([9e9ddb8](https://github.com/aidea-labs/stata-linter/commit/9e9ddb89ebe98835fe9024e0e0b16df8e31718e3))


### Bug Fixes

* **cli:** refine do-file discovery for fmt ([c8e143f](https://github.com/aidea-labs/stata-linter/commit/c8e143f1147ed35547d7c37388695c7ebfeb859e))
