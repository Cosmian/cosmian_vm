# -*- coding: utf-8 -*-
"""Tests for VM release metadata preparation and validation."""

import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / '.github/scripts/release/version.py'
FILES = (
    'Cargo.toml',
    'Cargo.lock',
    'CHANGELOG.md',
    'README.md',
    '.github/scripts/azure-new-instance.sh',
    '.github/scripts/push_packages.sh',
    '.github/workflows/release_main.yml',
    'ansible/group_vars/all.yml',
)


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for name in FILES:
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, target)
        with (self.root / 'Cargo.toml').open('rb') as file:
            self.old = tomllib.load(file)['workspace']['package']['version']
        major, minor, patch = self.old.split('.')
        self.new = f'{major}.{minor}.{int(patch) + 1}'

    def run_version(self, action, old=None):
        return subprocess.run(
            [sys.executable, str(SCRIPT), action],
            cwd=self.root,
            env=os.environ | {'OLD_VERSION': old or self.old, 'NEW_VERSION': self.new},
            text=True,
            capture_output=True,
        )

    def finish_metadata(self):
        for name in ('Cargo.lock', 'CHANGELOG.md'):
            path = self.root / name
            path.write_text(path.read_text().replace(self.old, self.new))

    def test_prepare_preserves_version_history(self):
        result = self.run_version('prepare')
        self.assertEqual(result.returncode, 0, result.stderr)
        readme = (self.root / 'README.md').read_text()
        self.assertIn(f'| {self.new}', readme)
        self.assertIn(f'| {self.old}', readme)
        self.finish_metadata()
        result = self.run_version('verify')
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_rejects_wrong_current_version(self):
        self.assertNotEqual(self.run_version('prepare', old='0.0.0').returncode, 0)

    def test_rejects_stale_lockfile_and_changelog(self):
        self.assertEqual(self.run_version('prepare').returncode, 0)
        self.assertNotEqual(self.run_version('verify').returncode, 0)
        self.finish_metadata()
        path = self.root / 'CHANGELOG.md'
        path.write_text(path.read_text().replace(self.new, self.old))
        self.assertNotEqual(self.run_version('verify').returncode, 0)

    def test_rejects_inconsistent_cloud_component_versions(self):
        path = self.root / '.github/workflows/release_main.yml'
        path.write_text(
            path.read_text().replace('base-version: 0.1.20', 'base-version: 0.1.21', 1)
        )
        result = self.run_version('prepare')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Inconsistent base-version', result.stderr)


if __name__ == '__main__':
    unittest.main()
