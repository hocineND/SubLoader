"""Offline policy tests. No Cargo invocation."""
import json
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import windows_audit as policy

WIN = "subloader v1.0\neframe v0.35\nreqwest v0.12\nrfd v0.15\n"
FULL = WIN + "zbus v5.19.0\n"
ITEM = {"advisory":{"id":policy.ADVISORY},"package":{"name":"zbus"}}


class AuditTests(unittest.TestCase):
    def simulate(self, issues, trees=(), retry=0, expected=1, initial=1):
        output = json.dumps({"vulnerabilities":{"list":issues}})
        calls = [SimpleNamespace(returncode=initial),
                 SimpleNamespace(returncode=1,stdout=output),
                 SimpleNamespace(returncode=retry)]
        with patch.object(policy.sys, "platform", "win32"), \
             patch.dict(policy.os.environ, {"CARGO_BUILD_TARGET":policy.TARGET}), \
             patch.object(policy.subprocess,"run",side_effect=calls) as run, \
             patch.object(policy.subprocess,"check_output",
                          side_effect=["host: "+policy.TARGET, *trees]):
            self.assertEqual(policy.audit(),expected)
            if run.call_count==3:
                self.assertEqual(trees, (WIN,WIN,FULL))
                self.assertEqual(run.call_args.args[0][-2:],["--ignore",policy.ADVISORY])
            else:
                self.assertNotIn("--ignore", run.call_args.args[0])

    def test_scoped_retry(self):
        self.simulate([ITEM],(WIN,WIN,FULL),expected=0)
        self.simulate([ITEM],(WIN,WIN,FULL),retry=1)

    def test_fail_closed(self):
        self.simulate([ITEM],(FULL,))
        self.simulate([ITEM],(WIN,FULL))
        self.simulate([ITEM],(WIN,WIN,WIN))
        for issues in [[],[ITEM,ITEM],[{}],None,
                       [dict(ITEM,package={"name":"other"})],
                       [dict(ITEM,advisory={"id":"other"})]]:
            self.simulate(issues)

    def test_original_status(self):
        for status in (0,2):
            self.simulate([],initial=status,expected=status)

    def test_missing_tree(self):
        for graph in ("","bad",WIN+"---"):
            with self.assertRaises(ValueError):
                policy.packages(graph)


if __name__=="__main__":
    unittest.main()
