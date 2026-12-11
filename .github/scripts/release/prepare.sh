#!/usr/bin/env bash
set -euo pipefail

if [[ "${OLD_VERSION}" != "${NEW_VERSION}" ]]; then
  python3 .github/scripts/release/version.py prepare
  cargo update --workspace --quiet
  cargo install --locked --no-default-features --bin git-cliff \
    --version 2.14.2 git-cliff --root "${RUNNER_TEMP}/release-tools"
  "${RUNNER_TEMP}/release-tools/bin/git-cliff" --unreleased \
    --prepend CHANGELOG.md --tag "${NEW_VERSION}"
fi
