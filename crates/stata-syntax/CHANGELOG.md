# Changelog

## [0.2.0](https://github.com/aidea-labs/stata-linter/compare/stata-syntax-v0.1.0...stata-syntax-v0.2.0) (2027-01-01)


### ⚠ BREAKING CHANGES

* **release:** stata-syntax adds the public PrefixKind::Simulate variant; stata-lint exposes its Span type and stata-fmt exposes stata-lint types. Release the coordinated workspace as 0.2.0 rather than silently changing public dependency type identities in a patch release.

### Bug Fixes

* align command abbreviations with Stata across parsing, lint and formatting ([#6](https://github.com/aidea-labs/stata-linter/issues/6)) ([7f428ee](https://github.com/aidea-labs/stata-linter/commit/7f428ee4356d2b09a80bf802acf85a02aa2e1aa8)), closes [#5](https://github.com/aidea-labs/stata-linter/issues/5)
* **syntax:** recognize simulate command prefixes ([#3](https://github.com/aidea-labs/stata-linter/issues/3)) ([7c27fde](https://github.com/aidea-labs/stata-linter/commit/7c27fdec7dd7a0e3ca276a4ab436d0964c3dca5f))


### Documentation

* **release:** document the coordinated pre-major API change ([#7](https://github.com/aidea-labs/stata-linter/issues/7)) ([c6d1092](https://github.com/aidea-labs/stata-linter/commit/c6d109286c2bb8ae9a20219dd904a13f21abd649))

## 0.1.0 (2026-12-31)


### Features

* **syntax:** analyze blocks and embedded language boundaries ([fb55f5e](https://github.com/aidea-labs/stata-linter/commit/fb55f5e5cbc0f0d81341c0db674ff48e97bebd48))
* **syntax:** parse logical commands and command clauses ([15f7e0a](https://github.com/aidea-labs/stata-linter/commit/15f7e0a881583b8eef163a972cdbf9eca3cbde0e))
* **syntax:** tokenize Stata source and preserve byte spans ([5478ada](https://github.com/aidea-labs/stata-linter/commit/5478adac8f8b282c3fd6d7a6242f0bfafa943fd9))
