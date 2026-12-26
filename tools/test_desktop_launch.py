import json
import runpy
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class DesktopLaunchTests(unittest.TestCase):
    def test_open_with_passes_multiple_files_as_uris_and_keeps_profile_flags(self):
        with tempfile.TemporaryDirectory(prefix='enzim-desktop-launch-') as scratch:
            root = Path(scratch)
            runtime = root / 'runtime'
            runtime.mkdir()
            (runtime / 'source-runtime.json').write_text(json.dumps({'source': {'source_commit': 'fixture'}}))
            first = root / 'report #é.html'
            first.write_text('<h1>report</h1>')
            missing = root / 'missing private name.pdf'
            second = (root / 'second.pdf').as_uri()
            argv = ['browser', str(first), '--binary', '/bin/true', '--runtime', str(runtime), '--profile', 'Business', second, str(missing), 'https://example.test/?q=one&two=2']
            with patch('sys.argv', argv), patch('os.execvp') as execute:
                runpy.run_path(str(ROOT / 'tools/browser'), run_name='__main__')
            command = execute.call_args.args[1]
            inputs = command[command.index('--browser') + 1:command.index('--profile')]
            self.assertEqual(inputs, [first.as_uri(), second, missing.as_uri(), 'https://example.test/?q=one&two=2'])
            self.assertEqual(command[-2:], ['--profile', 'Business'])

    def test_extension_review_preserves_runtime_launcher_and_the_local_path(self):
        with tempfile.TemporaryDirectory(prefix='enzim-extension-') as scratch:
            root = Path(scratch)
            (root / 'source-runtime.json').write_text(json.dumps({'source': {'source_commit': 'fixture'}}))
            manifest = root / 'local addon.json'
            argv = ['browser', '--binary', '/bin/true', '--runtime', str(root), '--check-extension', str(manifest)]
            with patch('sys.argv', argv), patch('os.execvp') as execute:
                runpy.run_path(str(ROOT / 'tools/browser'), run_name='__main__')
            command = execute.call_args.args[1]
            self.assertTrue(command[1].endswith('/tools/source_runtime.py'))
            self.assertNotIn('--browser', command)
            self.assertEqual(command[-3:], ['/bin/true', '--check-extension', str(manifest)])

if __name__ == '__main__':
    unittest.main()
