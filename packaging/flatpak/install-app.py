#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Install one Cargo executable and its exact credential guard into /app."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import struct
import subprocess

GUARD = 'libenzui_credential_guard.so'
TLS_CHECK = '/app/libexec/enzim-browser/check-tls-priority'
# GLib's default with the hybrid ML-KEM key exchange offered first.
TLS_PRIORITY = 'NORMAL:%COMPAT:+GROUP-X25519-MLKEM768'


def artifacts(messages, target):
    binaries, guards, filter_stores = set(), set(), set()
    completed = False
    for line in messages.splitlines():
        try:
            item = json.loads(line)
        except json.JSONDecodeError:
            continue
        if item.get('reason') == 'build-finished':
            if not item.get('success'):
                raise ValueError('Cargo build failed; refusing stale artifacts')
            completed = True
        if item.get('reason') == 'compiler-artifact' and item.get('target', {}).get('name') == target and item.get('executable'):
            binaries.add(Path(item['executable']))
        if item.get('reason') == 'build-script-executed':
            for name, value in item.get('env', []):
                if name == 'ENZUI_WPE_EXTENSION_DIR':
                    guards.add(Path(value) / GUARD)
                elif name == 'ENZIM_NATIVE_FILTER_OUTPUT':
                    filter_stores.add(Path(value))
    if not completed:
        raise ValueError('Cargo JSON does not contain a successful completed build')
    if len(binaries) != 1 or len(guards) != 1:
        raise ValueError('expected exactly one executable and one enzui-webkit guard in Cargo JSON; build only the selected app')
    binary, guard = binaries.pop(), guards.pop()
    if not binary.is_file() or not guard.is_file():
        raise ValueError('Cargo executable or credential guard is missing')
    filter_store = filter_stores.pop() if len(filter_stores) == 1 else None
    return binary, guard, filter_store


def launcher(target):
    if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.-]*', target):
        raise ValueError('invalid executable name')
    resources = Path(__file__).resolve().parents[2] / 'resources'
    lines = ['#!/bin/sh']
    for filename in ['startup-glibc.env', 'startup-wpe.env']:
        for line in (resources / filename).read_text().splitlines():
            name, value = line.split('=', 1)
            if not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*', name):
                raise ValueError('invalid startup environment variable')
            lines.append(f'if [ "${{{name}+x}}" != x ]; then export {name}={shlex.quote(value)}; fi')
    binary = shlex.quote('/app/libexec/enzim-browser/' + target)
    # Hardware-backed features can change even when the plugin binary is unchanged.
    lines.extend([
        'if [ -n "$XDG_CACHE_HOME" ] && [ -z "${GST_REGISTRY_1_0+x}${GST_REGISTRY+x}" ]; then',
        '    runtime=$(grep -E "^(runtime-commit|runtime-extensions|app-extensions)=" /.flatpak-info)',
        '    if [ -f /app/share/enzim-browser/gstreamer-1.0/base.bin ]; then',
        '        base=$(sha256sum /app/share/enzim-browser/gstreamer-1.0/base.bin)',
        '        runtime=$(printf "%s\\nbase-registry=%s" "$runtime" "${base%% *}")',
        '    fi',
        '    if [ -n "$runtime" ]; then',
        '        key=$(printf "%s" "$runtime" | sha256sum)',
        '        export GST_REGISTRY_1_0="$XDG_CACHE_HOME/gstreamer-1.0/registry.${key%% *}.bin"',
        '    fi',
        'fi',
    ])
    # Every HTTPS connection fails with a priority string that GnuTLS does not know.
    lines.append(f'if [ "${{G_TLS_GNUTLS_PRIORITY+x}}" != x ] && {TLS_CHECK} {TLS_PRIORITY} 2>/dev/null; then '
                 f'export G_TLS_GNUTLS_PRIORITY={TLS_PRIORITY}; fi')
    lines.append('export WEBKIT_FORCE_SANDBOX=1')
    lines.append('export ENZIM_WEBKIT_DEFER_RENDERER_PROBE=1')
    lines.append(f'exec /usr/local/bin/enzim-webkit-run --abi=1 -- {binary} "$@"')
    return '\n'.join(lines) + '\n'


def install_bundled_filters(output, prefix):
    if output is None:
        raise ValueError('expected one native filter build output')
    destination = prefix / 'share/enzim-browser/content-filters'
    destination.mkdir(parents=True, exist_ok=True)
    for mode in (5, 6, 9, 10):
        digest = hashlib.sha256((output / f'filters-{mode}.json').read_bytes()).hexdigest()
        target = destination / f'ContentRuleList-enzui-rules-v1-{digest}'
        shutil.copyfile(output / 'native' / f'{mode}.bin', target)
        target.chmod(0o644)


GST_REGISTRY_MAGIC = b'\xc0\xde\xf0\x0d'
GST_REGISTRY_FORMAT_VERSION = b'1.23.90'
HARDWARE_PLUGIN_NAMES = (
    'libgstnvcodec.so',
    'libgstva.so',
    'libgstqsv.so',
    'libgstvulkan.so',
    'libgstvideo4linux2.so',
    'libgstv4l2codecs.so',
    'libgstvaapi.so',
    'libgstkms.so',
    'libgstcuda.so',
)


def invalidate_hardware_plugins(raw, plugin_dirs):
    if len(raw) < 68 or raw[:4] != GST_REGISTRY_MAGIC:
        return False
    version = raw[4:68].split(b'\x00', 1)[0]
    if version != GST_REGISTRY_FORMAT_VERSION:
        return False
    for name in HARDWARE_PLUGIN_NAMES:
        candidates = []
        for directory in plugin_dirs:
            path = Path(directory) / name
            if path.is_file():
                candidates.append(path)
        needle = name.encode()
        offset = 0
        while True:
            idx = raw.find(needle, offset)
            if idx == -1:
                break
            offset = idx + len(needle)
            # Extract the exact null-terminated path recorded in the registry entry if present.
            start = raw.rfind(b'\x00', max(0, idx - 512), idx)
            end = raw.find(b'\x00', idx, min(len(raw), idx + len(needle) + 16))
            exact_candidates = []
            if start != -1 and end != -1:
                try:
                    entry_path = Path(raw[start + 1:end].decode('utf-8'))
                    if entry_path.is_file():
                        exact_candidates.append(entry_path)
                except UnicodeDecodeError:
                    pass
            patched = False
            for path in (*exact_candidates, *candidates):
                fsize_bytes = struct.pack('<Q', path.stat().st_size)
                pos = raw.rfind(fsize_bytes, max(0, idx - 512), idx)
                if pos != -1:
                    raw[pos:pos + 16] = b'\x00' * 16
                    patched = True
                    break
            if not patched:
                raise ValueError(f'failed to invalidate hardware plugin {name} in base registry')
    return True


def generate_base_media_registry(prefix):
    inspector = shutil.which('gst-inspect-1.0')
    if not inspector:
        return
    directory = prefix / 'share/enzim-browser/gstreamer-1.0'
    directory.mkdir(parents=True, exist_ok=True)
    registry = directory / 'base.bin'
    env = dict(
        os.environ,
        GST_REGISTRY_1_0=str(registry),
        CUDA_VISIBLE_DEVICES='',
        LIBVA_DRIVER_NAME='none',
    )
    result = subprocess.run([inspector, 'fakesink'], env=env, capture_output=True)
    if result.returncode != 0 or not registry.is_file():
        registry.unlink(missing_ok=True)
        return
    plugin_dirs = [
        *(p for p in os.environ.get('GST_PLUGIN_PATH_1_0', '').split(':') if p),
        '/usr/local/lib/gstreamer-1.0',
        '/usr/lib/x86_64-linux-gnu/gstreamer-1.0',
        '/usr/lib/aarch64-linux-gnu/gstreamer-1.0',
    ]
    raw = bytearray(registry.read_bytes())
    try:
        if not invalidate_hardware_plugins(raw, plugin_dirs):
            registry.unlink(missing_ok=True)
            return
    except ValueError:
        registry.unlink(missing_ok=True)
        raise
    registry.write_bytes(raw)
    registry.chmod(0o644)


def install(messages, target, prefix):
    script = launcher(target)
    binary, guard, filter_store = artifacts(messages, target)
    for directory in ['bin', 'libexec/enzim-browser', 'lib/wpe-extensions']:
        (prefix / directory).mkdir(parents=True, exist_ok=True)
    shutil.copy2(binary, prefix / 'libexec/enzim-browser' / target)
    shutil.copy2(guard, prefix / 'lib/wpe-extensions' / GUARD)
    install_bundled_filters(filter_store, prefix)
    generate_base_media_registry(prefix)
    wrapper = prefix / 'bin' / target
    wrapper.write_text(script)
    wrapper.chmod(0o755)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo-messages', type=Path, required=True)
    parser.add_argument('--target', required=True)
    parser.add_argument('--prefix', type=Path, default=Path('/app'))
    args = parser.parse_args()
    try:
        install(args.cargo_messages.read_text(), args.target, args.prefix)
    except (ValueError, OSError) as error:
        parser.exit(1, str(error) + '\n')


if __name__ == '__main__':
    main()
