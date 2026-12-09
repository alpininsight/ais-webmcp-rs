# Versioning

GitVersion is the version source of this repository. Its configuration is
[`GitVersion.yml`](../GitVersion.yml) (GitFlow, GitVersion 6.8.x), the same
layout as the other package repositories.

| Item | Source |
|---|---|
| Release version and tag `vX.Y.Z` | GitVersion `MajorMinorPatch` on `main`, calculated from `GitVersion.yml` and the tags |
| Crate version on crates.io | `version` in `Cargo.toml`; it must equal the tag without `v` |
| Changelog section | follows the same `X.Y.Z` |

There is one release version. `Cargo.toml` does not decide it; it carries the
GitVersion release version so that `cargo publish` uploads exactly that
version.

## Who sets the crate version

The maintainer sets `version` in `Cargo.toml` in the release pull request on
`develop`, before the `develop` → `main` promotion. The value is the GitVersion
`MajorMinorPatch` that `main` will have after the promotion. `Cargo.lock` is
updated with it (`cargo update --workspace` or a build).

Checks:

- `.github/workflows/version.yml` runs on pull requests and on pushes to
  `develop` and `main`. It writes GitVersion and the crate version to the step
  summary. On a push to `main` it fails when they differ. On pull requests and
  `develop` it only reports, because GitVersion already counts the bump of
  changes that are not released yet.
- `.github/workflows/release.yml` (manual dispatch on `main`) fails before any
  release when `Cargo.toml` and GitVersion differ.
- The crates.io publish workflow (`crates-publish.yml`) requires that the
  dispatched tag `vX.Y.Z` equals `version` in `Cargo.toml` of that tag.

## Release workflow

The central GitVersion and release reusables are in the private workflow
catalog, which public repositories cannot call. This repository therefore uses:

- GitVersion inline in `version.yml` and `release.yml`, with the same pinned
  GitVersion actions and version `6.8.x` as the central reusable;
- `release.yml`, a thin caller of the public catalog
  `alpininsight/.github/.github/workflows/create-release.yml`, pinned to a
  reviewed full commit SHA with the script digests, as in
  `insight-ui-webmcp`.

`release.yml` is a manual `workflow_dispatch` on `main`. With `release: false`
(default) it only calculates and validates the release identity. A GitHub
Release is created only with `release: true` and the release owner's go.
