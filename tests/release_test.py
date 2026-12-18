# -*- coding: utf-8 -*-
"""Tests for VM release metadata preparation and validation."""

import os
import re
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
    '.github/workflows/pull_request.yml',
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

    def run_version(self, action, old=None, *args):
        return subprocess.run(
            [sys.executable, str(SCRIPT), action, *args],
            cwd=self.root,
            env=os.environ | {'OLD_VERSION': old or self.old, 'NEW_VERSION': self.new},
            text=True,
            capture_output=True,
        )

    def finish_metadata(self):
        path = self.root / 'Cargo.lock'
        path.write_text(path.read_text().replace(self.old, self.new))
        self.add_changelog_entry()

    def add_changelog_entry(self, date='2026-01-02'):
        entry = self.root / 'entry.md'
        entry.write_text(f'## [{self.new}] - 2000-01-01\n\n### Fixes\n\n- A fix\n')
        return self.run_version('changelog', None, str(entry), date)

    def replace_in(self, name, old, new):
        path = self.root / name
        path.write_text(path.read_text().replace(old, new, 1))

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
        self.replace_in('CHANGELOG.md', f'## [{self.new}]', f'## [{self.old}]')
        self.assertNotEqual(self.run_version('verify').returncode, 0)

    def test_rejects_inconsistent_cloud_component_versions(self):
        path = self.root / '.github/workflows/release_main.yml'
        base = re.search(r'base-version: (\S+)', path.read_text()).group(1)
        self.replace_in(
            '.github/workflows/release_main.yml',
            f'base-version: {base}',
            'base-version: 99.0.0',
        )
        result = self.run_version('prepare')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Inconsistent base-version', result.stderr)

    def test_changelog_entry_goes_below_the_header_with_a_fixed_date(self):
        self.assertEqual(self.run_version('prepare').returncode, 0)
        result = self.add_changelog_entry()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = (self.root / 'CHANGELOG.md').read_text()
        self.assertTrue(text.startswith('# Changelog'))
        self.assertLess(text.index('# Changelog'), text.index(f'## [{self.new}] - 2026-01-02'))
        self.assertLess(text.index(f'## [{self.new}]'), text.index(f'## [{self.old}]'))
        self.assertNotIn('2000-01-01', text)

    def test_changelog_rejects_bad_header_entry_and_duplicates(self):
        self.assertEqual(self.add_changelog_entry().returncode, 0)
        self.assertNotEqual(self.add_changelog_entry().returncode, 0)
        self.replace_in('CHANGELOG.md', '# Changelog', 'Changelog')
        self.assertIn('must start', self.add_changelog_entry().stderr)
        entry = self.root / 'entry.md'
        entry.write_text('## [9.9.9] - 2000-01-01\n')
        self.assertNotEqual(self.run_version('changelog', None, str(entry), 'bad').returncode, 0)

    def test_verify_rejects_changelog_without_title_first(self):
        self.assertEqual(self.run_version('prepare').returncode, 0)
        self.finish_metadata()
        path = self.root / 'CHANGELOG.md'
        path.write_text(path.read_text().replace('# Changelog\n', '', 1) + '# Changelog\n')
        self.assertIn('must start', self.run_version('verify').stderr)

    def test_verify_rejects_validation_workflow_version_drift(self):
        self.assertEqual(self.run_version('prepare').returncode, 0)
        self.finish_metadata()
        workflow = '.github/workflows/pull_request.yml'
        kms = re.search(r'kms-version: (\S+)', (self.root / workflow).read_text()).group(1)
        self.replace_in(workflow, f'kms-version: {kms}', 'kms-version: 99.0.0')
        self.assertIn('kms-version', self.run_version('verify').stderr)

    def test_rejects_unknown_action(self):
        self.assertNotEqual(self.run_version('publish').returncode, 0)


if __name__ == '__main__':
    unittest.main()
