#!/usr/bin/env bash
set -euo pipefail

if [[ "${OLD_VERSION}" != "${NEW_VERSION}" ]]; then
  python3 .github/scripts/release/version.py prepare
  cargo update --workspace --quiet
  cargo install --locked --no-default-features --bin git-cliff \
    --version 2.14.2 git-cliff --root "${RUNNER_TEMP}/release-tools"
  entry="${RUNNER_TEMP}/changelog-entry.md"
  "${RUNNER_TEMP}/release-tools/bin/git-cliff" --unreleased \
    --tag "${NEW_VERSION}" --strip header --output "${entry}"
  python3 .github/scripts/release/version.py changelog "${entry}" \
    "$(git log -1 --format=%cs)"
fi
