import importlib.util
from pathlib import Path
import subprocess
import unittest


def load_installer():
    path = Path(__file__).resolve().parent / 'install-app.py'
    spec = importlib.util.spec_from_file_location('install_app', path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class FlatpakLauncherTests(unittest.TestCase):
    def test_force_sandbox_overrides_inherited_environment(self):
        installer = load_installer()
        script = installer.launcher('enzim-browser')
        lines = script.splitlines()
        self.assertIn('export WEBKIT_FORCE_SANDBOX=1', lines)
        self.assertFalse(any('WEBKIT_FORCE_SANDBOX+x' in line for line in lines))

        env_setup = '\n'.join(
            line for line in lines if not line.startswith('exec ')
        ) + '\nprintf "%s" "$WEBKIT_FORCE_SANDBOX"\n'
        for inherited in ('0', '', 'false'):
            out = subprocess.check_output(
                ['/bin/sh', '-c', env_setup],
                env={'PATH': '/usr/bin:/bin', 'WEBKIT_FORCE_SANDBOX': inherited},
                text=True,
            )
            self.assertEqual(out, '1', f'inherited WEBKIT_FORCE_SANDBOX={inherited!r}')


if __name__ == '__main__':
    unittest.main()
