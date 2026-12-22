"""Controls for browser ownership and non-additive memory accounting."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock
import memory_snapshot as m
from benchmark_memory_short import enforce_owned_limits, require_audited


class MemoryAccounting(unittest.TestCase):
    def test_fork_between_membership_and_process_snapshots_stays_in_owned_unit(self):
        root = Path('/sys/fs/cgroup/user.slice/browser.service')
        table = {2: {'cgroup': '/user.slice/browser.service'}}
        with mock.patch.object(m, 'members', return_value={1, 2, 3}) as members:
            roots, contaminated = m.cgroup_roots(root, {2}, table, {1, 2})
        self.assertEqual(roots, [root])
        self.assertEqual(contaminated, [])
        members.assert_not_called()

    def test_shared_parent_and_similarly_named_sibling_still_refuse_limit_changes(self):
        root = Path('/sys/fs/cgroup/user.slice/browser.service')
        for group in ['/user.slice', '/user.slice/browser.service-extra.scope']:
            with self.subTest(group=group), mock.patch.object(m, 'members', return_value={2, 99}):
                roots, contaminated = m.cgroup_roots(root, {2}, {2: {'cgroup': group}}, {1, 2})
                self.assertEqual(roots, [root])
                self.assertEqual(contaminated, ['/sys/fs/cgroup' + group])
                sample = {'audit': {'contaminated_extra_cgroups': contaminated}, 'cgroups': []}
                applied = {}
                with mock.patch('benchmark_memory_short.subprocess.run') as run:
                    with self.assertRaisesRegex(RuntimeError, 'shared cgroup'):
                        enforce_owned_limits(sample, '3G', applied)
                run.assert_not_called()
                self.assertEqual(applied, {})

    def test_exclusive_escaped_scope_remains_a_separate_accounted_root(self):
        root = Path('/sys/fs/cgroup/user.slice/browser.service')
        extra = Path('/sys/fs/cgroup/user.slice/private-renderer.scope')
        with mock.patch.object(m, 'members', return_value={2}):
            roots, contaminated = m.cgroup_roots(root, {2}, {2: {'cgroup': '/user.slice/private-renderer.scope'}}, {1, 2})
        self.assertEqual(set(roots), {root, extra})
        self.assertEqual(contaminated, [])

    def test_shared_drm_descriptor_counts_once_across_processes(self):
        clients = {}
        f = {'drm-pdev': '0000:00:02.0', 'drm-client-id': '7',
             'drm-resident-system0': '100 MiB', 'drm-shared-system0': '0'}
        self.assertTrue(m.add_drm_client(clients, f, 10, 3))
        self.assertTrue(m.add_drm_client(clients, f, 10, 9))
        self.assertTrue(m.add_drm_client(clients, f, 11, 5))
        self.assertEqual(len(clients), 1)
        self.assertEqual(len(next(iter(clients.values()))['holders']), 3)
        self.assertEqual(m.drm_bounds(list(clients.values()))['resident_upper_bytes'], 100 * 2**20)

if __name__ == '__main__':
    unittest.main()
