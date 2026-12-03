import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parent.parent
spec=importlib.util.spec_from_file_location('native_install',ROOT/'install_native.py')
installer=importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)


class InstallerTests(unittest.TestCase):
    def test_reversible_install_preserves_original_files_modes_and_startup_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            home=Path(temporary)
            for app in ['laptop-calendar','laptop-activity']:
                root=home/'.local/share'/app;root.mkdir(parents=True);(root/'backend.py').write_text('original adapter\n')
            binary=home/'.local/lib/laptop-native-widgets/laptop-native-widgets';binary.parent.mkdir(parents=True);binary.write_bytes(b'original binary');binary.chmod(0o755)
            unit=home/'.config/systemd/user/laptop-calendar-widget.service';unit.parent.mkdir(parents=True);unit.write_text('original unit\n')
            calls=[]
            def service(*args,check=True):
                calls.append(args)
                code=0
                if args[0]=='is-active':code=0 if 'calendar' in args[1] else 3
                if args[0]=='cat':code=1
                return subprocess.CompletedProcess(args,code,'','')
            with patch.object(installer,'HOME',home),patch.object(installer,'service',side_effect=service),patch.object(sys,'argv',['install_native.py','--mode','both','--binary',str(ROOT/'target/release/laptop-native-widgets')]):
                installer.main()
                self.assertEqual(unit.read_text(),'original unit\n')
                self.assertEqual(binary.read_bytes(),(ROOT/'target/release/laptop-native-widgets').read_bytes())
                manifest=next((home/'.local/state/laptop-native-widgets').glob('*/manifest.json'))
                self.assertEqual(manifest.stat().st_mode & 0o777,0o600)
                self.assertEqual(json.loads(manifest.read_text())['active'],['laptop-calendar-widget.service'])
                self.assertNotIn(('start','laptop-activity@github.service'),calls)
                installer.restore(manifest)
                self.assertEqual(binary.read_bytes(),b'original binary')
                self.assertEqual(binary.stat().st_mode & 0o777,0o755)
                self.assertFalse((home/'.local/share/laptop-activity/rust_sync_worker.py').exists())
                self.assertFalse((home/'.config/systemd/user/laptop-activity@github.service').exists())
                self.assertEqual(unit.read_text(),'original unit\n')


if __name__=='__main__':unittest.main()
