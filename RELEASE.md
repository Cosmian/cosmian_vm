# Release

## Table of contents

- [Release](#release)
  - [Table of contents](#table-of-contents)
  - [Automated release](#automated-release)
  - [Step by step](#step-by-step)

## Automated release

The **Prepare a VM release** workflow prepares a release from `main`. Enter the current and target VM versions; use the same value for both only when the target version is already prepared. The workflow updates the version references and changelog, then validates the release branch with the existing cloud CI before merging and tagging. The tag starts the existing marketplace publication workflows.

The `RELEASE_TOKEN` secret must be able to update protected branches and tags and trigger workflows. The release-branch CI builds and cleans up resources on AWS, Azure and GCP. Runs are queued, never cancelled. If a run fails after branch creation, fix the cause (push a fix to `release/X.Y.Z` if its CI failed) and run the workflow again with the same versions: it resumes and skips the steps already done.

Base-image recreation remains optional and manual, as described below. Update the base-image and product versions in `release_main.yml` on `main` before starting the automated release; the new versions correspondence row is derived from those values. Update the GitHub release description after publication.

The steps below describe the manual procedure and the optional base-image recreation.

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
