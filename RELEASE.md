# Release

## Table of contents

- [Release](#release)
  - [Table of contents](#table-of-contents)
  - [Automated release](#automated-release)
  - [Step by step](#step-by-step)

## Automated release

The **Prepare a VM release** workflow (`release.yml`, run from `main`) prepares a release from `main`, which has no `develop` branch. Enter the current and target VM versions; use the same value for both only when the target version is already prepared. The workflow:

1. updates the version references and generates the `CHANGELOG.md` entry with git-cliff (dated with the last commit of `main`, so that a rerun on another day gives the same result);
2. creates `release/X.Y.Z` and validates it with the cloud CI (`pull_request.yml`, started by the push on `release/**`; the build runs on AWS, Azure and GCP and cleans up its resources);
3. merges the release into `main`, tags `X.Y.Z` and deletes the release branch. The tag starts the existing marketplace publication workflows.

Prerequisites and constraints:

- The `PAT_TOKEN` secret (organization secret; a personal access token with `repo` and `workflow` scopes) must be able to push to the protected `main`, push tags and trigger workflows.
- Update the base-image and product versions in `release_main.yml` **and** in `pull_request.yml` on `main` before starting; the release is refused if the `kms-version` and `ai-runner-version` of `pull_request.yml` differ from `release_main.yml`. The new versions correspondence row is derived from `release_main.yml`.
- Do not merge anything into `main` between the start and the end of the run (validation lasts 1 to 2 hours): the release is refused if `main` moved. In that case merge `main` into `release/X.Y.Z`, push, and run the workflow again.
- The cloud workflows use the concurrency groups `marketplace_aws`, `marketplace_azure` and `marketplace_gcp`, without cancellation of the running job. A pending run of another branch or pull request can replace a pending run of the release validation, which then fails: do not open other cloud runs while a release validates.
- Runs of the release workflow are queued, never cancelled. If a run fails after branch creation, fix the cause (push a fix to `release/X.Y.Z` if its CI failed) and run the workflow again with the same versions: it resumes and skips the steps already done.
- Once the tag is pushed, the release branch is deleted and the release workflow cannot resume. If a publication workflow fails on the tag, re-run that failed run (`release_main.yml`); never move the tag.
- Recreate the base image (optional, manual, step 2 below) on a branch **before** starting the automated release, and merge it into `main`.
- Update the GitHub release description after publication.

The steps below describe the manual procedure and the optional base-image recreation. `.github/scripts/release.sh` belongs to the manual procedure.

## Step by step

To proceed a new release, please follow the steps below:

1. Create a new git-branch: `git checkout -b release/X.Y.Z`. Refer to the [CHANGELOG.md](CHANGELOG.md) for the version number.

2. (Possibly) Release the Cosmian Base VM image.

   - Increase the version number in the [CHANGELOG_BASE_IMAGES.md](CHANGELOG_BASE_IMAGES.md) file.
   - Increase the version number in the [README.md](README.md) file, Section `Versions correspondence`.
   - Edit the [CHANGELOG.md](CHANGELOG.md) file to add a new line describing the `Cosmian Base Image` changes.
   - Replace all old version numbers of the Cosmian Base VM image in:
     - `base_main.yml`
     - `release_main.yml`
   - Commit the changes: `git commit -am "chore: create new Cosmian Base Image version X.Y.Z" && git push`
   - Eventually discard the pipelines related to the last commit.
   - Run manually the workflow [Manual base images recreation](https://github.com/Cosmian/cosmian_vm/actions/workflows/base_main.yml)
     - Run workflow on branch `release/X.Y.Z`

3. Release the Cosmian VM images.

   - Increase the version number in the [CHANGELOG.md](CHANGELOG.md) file.
   - Increase the version number in the [README.md](README.md) file, Section `Versions correspondence`.
   - Increase the version number in the [cargo.toml root file](Cargo.toml).
   - Do a cargo build a the root of the project to update the Cargo.lock file.
   - Replace everywhere old version numbers of the Cosmian VM image. In particular, in these 2 files:
     - `pull_request.yml`
     - `release_main.yml`
   - Once the CI pipeline is green, merge it into the `main` branch.
   - Next, create a final tag to launch the release pipeline which will publish the Cosmian VM images on the marketplaces:
     - `git tag X.Y.Z -m "fix: this is why we did a new version"`
     - `git push --tags`

4. Edit and update Github release description:

   - Copy the CHANGELOG.md new entry in the [GitHub release](https://github.com/Cosmian/cosmian_vm/releases) page.
