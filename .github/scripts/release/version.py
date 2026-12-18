#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Prepare and validate the VM release metadata."""

import os
import re
import sys
import tomllib
from pathlib import Path

VERSION_FIELDS = {
    'Cargo.toml': (
        r'(?ms)^(\[workspace\.package\][ \t]*\n(?:(?!\[)[^\n]*\n)*?version = ")OLD_VERSION(")$',
    ),
    '.github/scripts/azure-new-instance.sh': (
        r'(?m)^(\s*IMAGE_NAME="[^"]*/versions/)OLD_VERSION(")$',
    ),
    '.github/scripts/push_packages.sh': (r'(?m)^(VERSION=)OLD_VERSION()$',),
    'ansible/group_vars/all.yml': (
        r'(?m)^(cosmian_vm_version:\s*)OLD_VERSION()$',
        r'(?m)^(package_version:\s*)OLD_VERSION()$',
    ),
}


def manifest(path):
    with Path(path).open('rb') as file:
        return tomllib.load(file)


def replace(path, pattern, old, new):
    file = Path(path)
    text = file.read_text()
    pattern = pattern.replace('OLD_VERSION', re.escape(old))
    changed, count = re.subn(
        pattern, lambda match: match.group(1) + new + match.group(2), text
    )
    if count != 1:
        sys.exit(f'Expected exactly one version reference in {path}, found {count}.')
    file.write_text(changed)


def release_components():
    contents = Path('.github/workflows/release_main.yml').read_text()
    values = []
    for key in ('base-version', 'kms-version', 'ai-runner-version'):
        found = set(re.findall(rf'(?m)^\s+{key}:\s*(\d+\.\d+\.\d+)\s*$', contents))
        if len(found) != 1:
            sys.exit(f'Inconsistent {key} in release_main.yml.')
        values.append(found.pop())
    return values


def table_rows():
    text = Path('README.md').read_text()
    match = re.search(r'(?ms)^## Versions correspondence\s*\n(.*?)(?=^## |\Z)', text)
    if not match:
        sys.exit('Missing versions correspondence table.')
    return [
        [cell.strip() for cell in line.strip().strip('|').split('|')]
        for line in match.group(1).splitlines()
        if line.startswith('|') and re.match(r'\|\s*\d', line)
    ]


def workflow_values(path, key):
    contents = Path(path).read_text()
    return set(re.findall(rf'(?m)^\s+{key}:\s*(\d+\.\d+\.\d+)\s*$', contents))


def changelog(entry_path, date, new):
    """Insert the git-cliff entry below the changelog header, dated deterministically.

    The date comes from the source branch HEAD, not from today, so that a rerun
    on another day produces the same patch and the release resumes.
    """
    path = Path('CHANGELOG.md')
    text = path.read_text()
    if not text.startswith('# Changelog'):
        sys.exit('CHANGELOG.md must start with "# Changelog".')
    entry = Path(entry_path).read_text().strip()
    prefix = f'## [{new}] - '
    if not entry.startswith(prefix) or not re.fullmatch(r'\d{4}-\d{2}-\d{2}', date):
        sys.exit(f'The generated changelog entry does not start with "{prefix}".')
    first = re.search(r'(?m)^## \[', text)
    if not first or f'## [{new}]' in text:
        sys.exit(f'CHANGELOG.md has no previous entry or already has {new}.')
    body = entry.partition('\n')[2]
    entry = f'{prefix}{date}\n{body}'
    path.write_text(text[: first.start()] + entry + '\n\n' + text[first.start() :])


def prepare(old, new):
    if manifest('Cargo.toml')['workspace']['package']['version'] != old:
        sys.exit('Workspace version does not match the current version.')
    rows = table_rows()
    if not rows or rows[0][1] != old or any(row[1] == new for row in rows):
        sys.exit('Versions correspondence table is not ready for the release.')
    base, kms, ai = release_components()
    for path, patterns in VERSION_FIELDS.items():
        for pattern in patterns:
            replace(path, pattern, old, new)
    path = Path('README.md')
    text = path.read_text()
    section = text.index('## Versions correspondence')
    old_row = re.search(
        rf'(?m)^\|[^\n|]*\|\s*{re.escape(old)}\s*\|[^\n]*$', text[section:]
    )
    if not old_row:
        sys.exit('Cannot find the latest VM version table row.')
    new_row = f'| {base:<10} | {new:<11} | {kms:<11} | {ai:<17} |\n'
    position = section + old_row.start()
    path.write_text(text[:position] + new_row + text[position:])


def verify(version):
    if manifest('Cargo.toml')['workspace']['package']['version'] != version:
        sys.exit('Workspace version does not match the release version.')
    packages = manifest('Cargo.lock')['package']
    for name in ('cosmian_vm', 'cosmian_vm_agent', 'cosmian_vm_client', 'ima'):
        if not any(p['name'] == name and p['version'] == version for p in packages):
            sys.exit(f'{name} in Cargo.lock does not match the release version.')
    for path, patterns in VERSION_FIELDS.items():
        text = Path(path).read_text()
        for pattern in patterns:
            if (
                len(
                    re.findall(pattern.replace('OLD_VERSION', re.escape(version)), text)
                )
                != 1
            ):
                sys.exit(f'{path} does not contain the expected release version.')
    base, kms, ai = release_components()
    rows = table_rows()
    if not rows or rows[0] != [base, version, kms, ai]:
        sys.exit(
            'Latest versions correspondence does not match release workflow inputs.'
        )
    for key, expected in (('kms-version', kms), ('ai-runner-version', ai)):
        if workflow_values('.github/workflows/pull_request.yml', key) != {expected}:
            sys.exit(f'{key} in pull_request.yml differs from release_main.yml.')
    text = Path('CHANGELOG.md').read_text()
    if not text.startswith('# Changelog'):
        sys.exit('CHANGELOG.md must start with "# Changelog".')
    heading = re.search(r'(?m)^## \[([^\]]+)\]', text)
    if not heading or heading.group(1) != version:
        sys.exit('The latest changelog entry does not match the release version.')


if __name__ == '__main__':
    action = sys.argv[1]
    new_version = os.environ['NEW_VERSION']
    if action == 'prepare':
        prepare(os.environ['OLD_VERSION'], new_version)
    elif action == 'changelog':
        changelog(sys.argv[2], sys.argv[3], new_version)
    elif action == 'verify':
        verify(new_version)
    else:
        sys.exit(f'Unknown action: {action}')
