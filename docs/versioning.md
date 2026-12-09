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

## What GitVersion reports per branch

`GitVersion.yml` is the org standard from `alpininsight/.github-private`:
`main` and `develop` both use `increment: Patch`, and `no-bump-message` lists
`chore`, `docs`, `style`, `test`, `ci`, `build` and `revert`. GitVersion 6.8.x
applies the branch increment once for the commits after the version source
(the tag `v0.0.1`), even when every commit subject is no-bump. Merge commits
("Merge pull request #N …", "Merge branch …", the `develop` → `main`
promotion) match no bump rule either and fall back to the same Patch
increment. Adding the merge headlines to `no-bump-message` does not change the
result (tested locally with GitVersion 6.8.2).

| State | GitVersion `MajorMinorPatch` | GitVersion `SemVer` |
|---|---|---|
| `main` on the tag `v0.0.1` | `0.0.1` | `0.0.1` |
| `develop` (contains the sync merge #3 and #4) | `0.0.2` | `0.0.2-alpha.N` |
| `main` after the next `develop` → `main` promotion | `0.0.2` | `0.0.2` |

`develop` is the integration branch and carries the prerelease `alpha`; `main`
is the stable release branch. The next release is therefore `0.0.2`.
`Cargo.toml` and `Cargo.lock` are set to `0.0.2` in this pull request, so that
`develop` and `main` after the promotion agree with the crate version. A
release is only created by the manual `release.yml` dispatch with
`release: true` and the release owner's go; crates.io gets `0.0.2` only by a
manual dispatch of `crates-publish.yml` (#5) on `main` with the tag `v0.0.2`.

Checks:

- `.github/workflows/version.yml` runs on pull requests and on pushes to
  `develop` and `main`. It writes GitVersion and the crate version to the step
  summary. On a push to `main` it fails when they differ. On pull requests and
  on `develop` it only reports, because `develop` may carry the next GitVersion
  version before the release pull request sets `Cargo.toml` to it.
- `.github/workflows/release.yml` (manual dispatch on `main`) fails before any
  release when `Cargo.toml` and GitVersion differ.
- The crates.io publish workflow (`crates-publish.yml`) requires that the
  dispatched tag `vX.Y.Z` equals `version` in `Cargo.toml` of that tag.

## Release workflow

Release flow: release pull request on `develop` (sets `Cargo.toml` and
`Cargo.lock`) → promotion `develop` → `main` (merge commit) → manual
`release.yml` dispatch on `main`, which creates the GitHub Release and the tag
`vX.Y.Z` on the `main` head → manual `crates-publish.yml` dispatch (#5) on
`main` with that tag. `crates-publish.yml` requires the tag to point at the
`main` head, so a crates.io publish happens before the next promotion.

### Why the public catalog

`alpininsight/ais-webmcp-rs` is a **public** repository. The central
`gitversion-reusable.yml` and `reusable-release.yml` live in the private
catalog `alpininsight/.github-private`, whose workflow access is limited to
private repositories of the organization (`access_level: organization`), so a
public caller cannot use them. Those reusables also run on the self-hosted
pool `ci-general`, which does not admit public repositories. The open-core
standard puts contributor CI of public package repositories on GitHub-hosted
`ubuntu-latest`.

The public catalog `alpininsight/.github` is the catalog for public
repositories. It offers `create-release.yml`, which creates or reuses the
GitHub Release and tag for a given `target_version`, but no GitVersion
calculation; the caller supplies the version. Therefore this repository, like
the public `insight-ui-webmcp`, uses:

- GitVersion inline in `version.yml` and `release.yml`, with the same pinned
  GitVersion actions and version `6.8.x` as the central reusable;
- `release.yml`, a thin caller of the public catalog
  `alpininsight/.github/.github/workflows/create-release.yml`, pinned to a
  reviewed full commit SHA with the script digests, as in
  `insight-ui-webmcp`.

This detour is recorded as a follow-up on
https://github.com/alpininsight/.github-private/issues/1173, together with the
missing central Rust reusable and the crates.io publication standard.

`release.yml` is a manual `workflow_dispatch` on `main`. With `release: false`
(default) it only calculates and validates the release identity. A GitHub
Release is created only with `release: true` and the release owner's go.
