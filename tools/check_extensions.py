#!/usr/bin/env python3
"""Exercise the actual validation entry point with inert files and a disposable profile."""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / 'examples/extensions'

with tempfile.TemporaryDirectory(prefix='enzim-extension-cli-') as scratch:
    tmp = Path(scratch)
    env = os.environ.copy()
    for key in ['XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME', 'XDG_DATA_HOME']:
        env[key] = str(tmp / key)

    def check(file, status, marker):
        result = subprocess.run(
            [str(ROOT / 'tools/browser'), '--check-extension', str(file)],
            cwd=ROOT, env=env, capture_output=True, text=True, timeout=30,
        )
        output = result.stdout + result.stderr
        if result.returncode != status or marker not in output:
            raise RuntimeError(f'{file.name}: exit {result.returncode}: {output}')
        print(f'{file.name}: exit {status}, found {marker!r}')

    check(EXAMPLES / 'wrap-code.json', 0, 'Wrap code')
    check(EXAMPLES / 'quiet-wiki.json', 0, 'Block image, media from https://upload.wikimedia.org')
    check(ROOT / 'tools/fixtures/extension-lab/manifest.json', 0, 'WebKit compiled and reloaded')
    check(EXAMPLES / 'login-shortcut.json', 0, 'No password access')
    for extension, title in (
        ('youtube-tools', 'Youtube+ 1.2'),
        ('segment-skip', 'SkipSponsor 1.4'),
        ('image-lookup', 'Reverse Image Search 1.2'),
        ('banner-choices', 'Auto GDPR 1.2'),
        ('tab-gain', 'Volume Control 1.2'),
        ('archive-lens', 'Check Archive 1.2'),
        ('cache-sweep', 'Cache Control 1.2'),
        ('page-recipes', 'Custom Scripts 1.2'),
        ('media-saver', 'Media Downloader 1.2'),
        ('night-palette', 'Dark Pages 1.2'),
    ):
        check(ROOT / 'dev-extensions/packages' / f'{extension}.enzim.json', 0, title)
        check(ROOT / 'dev-extensions/src' / extension / 'manifest.json', 0, 'checked flat-color SVG')
    invalid = tmp / 'not approved.json'
    invalid.write_text((ROOT / 'dev-extensions/packages/youtube-tools.enzim.json').read_text().replace('www.youtube.com', 'other.example.org'))
    check(invalid, 2, 'Toolbar tools require toolbarAction and their site scope. Only contextMenus may be added.')
    invalid.write_text((EXAMPLES / 'quiet-wiki.json').read_text().replace('en.wikipedia.org', '*.example.org'))
    check(invalid, 2, 'distinct HTTPS site patterns')
    invalid.write_text((EXAMPLES / 'login-shortcut.json').read_text().replace('passwordPicker', 'readPasswords'))
    check(invalid, 2, 'Invalid enzim extension')
    link = tmp / 'unsupported link.json'
    link.symlink_to(EXAMPLES / 'quiet-wiki.json')
    check(link, 2, 'Cannot open')
    if any((tmp / key).exists() for key in ('XDG_CONFIG_HOME', 'XDG_STATE_HOME', 'XDG_DATA_HOME')):
        raise RuntimeError('Offline review unexpectedly initialized a browser profile')
