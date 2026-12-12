# crates.io release

The crate `ais-webmcp` is published to [crates.io](https://crates.io/crates/ais-webmcp)
by the workflow `.github/workflows/crates-publish.yml` in this repository.
The workflow uses crates.io Trusted Publishing (OIDC): it exchanges a GitHub
OIDC token for a short-lived crates.io token. The repository stores no
crates.io token.

## Trusted Publisher on crates.io

crates.io binds a Trusted Publisher to the repository and the workflow file.
After the crate exists on crates.io, the owner adds it under
crates.io -> crate `ais-webmcp` -> Settings -> Trusted Publishing:

| Field | Value |
|---|---|
| Repository owner | `alpininsight` |
| Repository name | `ais-webmcp-rs` |
| Workflow filename | `crates-publish.yml` |
| Environment | `crates-ais-webmcp-rs` |

The first version is published once by hand by the owner, because a Trusted
Publisher can only be added to a crate that already exists.

## Publishing a version

1. The release is promoted to `main` and tagged `vX.Y.Z`. The tag must point at
   the `main` head, and `X.Y.Z` must equal `version` in `Cargo.toml`.
2. Start the workflow on `main` with that tag:

   ```sh
   gh workflow run crates-publish.yml --repo alpininsight/ais-webmcp-rs --ref main -f tag=vX.Y.Z
   ```

3. The job waits for approval on the environment `crates-ais-webmcp-rs`.
4. Before the upload, the workflow checks the tag (it must point at the
   `main` head), the crate version and the environment protection, then runs
   `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test --locked` and `cargo package --locked`.
5. Directly before `cargo publish --locked`, the workflow fetches `main` again
   and checks once more that the tag points at the `main` head. `main` can
   move on while the environment approval is pending; in that case nothing is
   uploaded.
6. After `cargo publish --locked`, the workflow checks that
   `https://crates.io/api/v1/crates/ais-webmcp/<version>` returns HTTP 200.

Published versions cannot be replaced, only yanked.

## Already published versions

The first version is published once by hand by the owner. The workflow has a
first job, `publication-status`, that has no environment and therefore never
waits for an approval. It first checks that the tag is a stable `vX.Y.Z`,
points at the checked-out commit and equals `version` in `Cargo.toml`. Then it
checks `https://crates.io/api/v1/crates/ais-webmcp/<version>`:

| HTTP status | Meaning | Publish job |
|---|---|---|
| 200 | already published | skipped: no deployment, no environment approval, no upload |
| 404 | not published yet | runs and waits for the environment approval |
| any other status | unknown | the check fails, nothing is published |

A dispatch for a version that is already on crates.io therefore ends green
without an approval request. The result is written to the step summary. This
also holds for an older tag that is no longer the `main` head: the check that
the tag points at the `main` head runs in `publication-status` only when the
version is not on crates.io yet (HTTP 404), so it cannot turn a dispatch for an
already published version red.
