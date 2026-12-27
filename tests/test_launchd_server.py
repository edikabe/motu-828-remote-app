import io
import os
import plistlib
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from scripts import launchd_server as agent


class LaunchAgentTest(unittest.TestCase):
    def test_install_writes_private_job_and_retries_failed_starts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            plist = root / 'LaunchAgents' / 'server.plist'
            settings = {'MOTU_SERIAL': 'fixture', 'MOTU_PORT': '1281'}
            with patch.multiple(agent, PLIST=plist, LOG_DIR=root / 'logs', BINARY=Path('/bin/sh')), \
                    patch.dict(os.environ, {**settings, 'UNRELATED': 'private'}, clear=True), \
                    patch.object(agent, 'loaded', return_value=False), \
                    patch.object(agent, 'launchctl') as ctl, redirect_stdout(io.StringIO()) as out:
                agent.install()
            job = plistlib.loads(plist.read_bytes())
            self.assertEqual(plist.stat().st_mode & 0o777, 0o600)
            self.assertEqual(job['ProgramArguments'], ['/bin/sh', 'serve'])
            self.assertEqual(job['EnvironmentVariables'], settings)
            self.assertTrue(job['RunAtLoad'])
            self.assertEqual(job['KeepAlive'], {'SuccessfulExit': False})
            self.assertEqual(job['ThrottleInterval'], 30)
            self.assertNotIn('fixture', out.getvalue())
            ctl.assert_called_with('bootstrap', agent.DOMAIN, str(plist))

    def test_status_distinguishes_running_waiting_and_unloaded_without_dumping_env(self):
        for row, expected in [('123\t0\t' + agent.LABEL, 'PID 123'),
                              ('-\t1\t' + agent.LABEL, 'sans processus'), ('', 'arrêté')]:
            with self.subTest(row=row), patch.object(agent.subprocess, 'run') as run, \
                    redirect_stdout(io.StringIO()) as out:
                run.return_value.stdout = '42\t0\tother.service\n' + row
                agent.status()
                self.assertEqual(run.call_args.args[0], ['/bin/launchctl', 'list'])
                self.assertIn(expected, out.getvalue())
                self.assertNotIn('other.service', out.getvalue())
