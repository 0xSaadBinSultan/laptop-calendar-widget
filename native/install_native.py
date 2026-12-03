#!/usr/bin/env python3
"""Install reversible Rust GTK interfaces over existing widget sync adapters."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
HOME = Path.home()


def service(*args, check=True):
    env = dict(os.environ, XDG_RUNTIME_DIR=f'/run/user/{os.getuid()}', DBUS_SESSION_BUS_ADDRESS=f'unix:path=/run/user/{os.getuid()}/bus')
    return subprocess.run(['systemctl', '--user', *args], env=env, capture_output=True, text=True, check=check)


def quoted(path):
    return '"' + str(path).replace('\\', '\\\\').replace('"', '\\"').replace('%', '%%') + '"'


def restore(manifest):
    records = json.loads(manifest.read_text())
    for unit in records['units']:
        service('stop', unit, check=False)
    for item in reversed(records['files']):
        path = Path(item['path'])
        if item['existed']:
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(manifest.parent/item['saved'], path)
            path.chmod(item['mode'])
        else:
            path.unlink(missing_ok=True)
    service('daemon-reload')
    for unit in records['active']:
        service('restart', unit)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=['calendar', 'activity', 'both'], default='both')
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/laptop-native-widgets')
    parser.add_argument('--rollback', type=Path, help='Restore a private install manifest')
    args = parser.parse_args()
    if os.geteuid() == 0:
        raise SystemExit('Run as your desktop user, without sudo.')
    if args.rollback:
        restore(args.rollback.resolve(strict=True))
        print('Original interfaces restored.')
        return
    if not args.binary.is_file():
        raise SystemExit('Build first: cargo build --release --locked')
    subprocess.run([str(args.binary.resolve())], check=True, stdout=subprocess.DEVNULL)
    kinds = (['calendar'] if args.mode == 'calendar' else ['github','codeforces','leetcode'] if args.mode == 'activity' else ['calendar','github','codeforces','leetcode'])
    backends = {kind: HOME/'.local/share'/('laptop-calendar' if kind=='calendar' else 'laptop-activity') for kind in kinds}
    for root in set(backends.values()):
        if not (root/'backend.py').is_file():
            raise SystemExit('Install the Python provider adapters first: ' + str(root))
    units = {kind: 'laptop-calendar-widget.service' if kind=='calendar' else f'laptop-activity@{kind}.service' for kind in kinds}
    active = [unit for unit in units.values() if service('is-active',unit,check=False).returncode==0]
    backup = HOME/'.local/state/laptop-native-widgets'/datetime.now().strftime('%Y%m%d-%H%M%S')
    backup.mkdir(parents=True, mode=0o700, exist_ok=False)
    binary = HOME/'.local/lib/laptop-native-widgets/laptop-native-widgets'
    records={'files':[], 'active':active, 'units':list(units.values())}
    manifest=backup/'manifest.json'
    def record(path):
        if path.is_symlink():
            raise RuntimeError('Refusing to replace a symlink: ' + path.name)
        saved=str(len(records['files']))
        if path.exists():
            shutil.copy2(path,backup/saved)
            (backup/saved).chmod(0o600)
        records['files'].append({'path':str(path),'existed':path.exists(),'saved':saved,'mode':path.stat().st_mode & 0o777 if path.exists() else 0o644})
        manifest.write_text(json.dumps(records,indent=2))
        manifest.chmod(0o600)
    try:
        for unit in active:
            service('stop',unit)
        record(binary)
        binary.parent.mkdir(parents=True,exist_ok=True)
        temporary=binary.with_name('.native-install-' + str(os.getpid()))
        shutil.copy2(args.binary,temporary)
        temporary.chmod(0o755)
        os.replace(temporary,binary)
        for backend in set(backends.values()):
            record(backend/'rust_sync_worker.py')
            shutil.copy2(ROOT/'rust_sync_worker.py',backend/'rust_sync_worker.py')
        for kind,unit in units.items():
            unit_path=HOME/'.config/systemd/user'/unit
            if not unit_path.exists() and service('cat',unit,check=False).returncode!=0:
                record(unit_path)
                unit_path.parent.mkdir(parents=True,exist_ok=True)
                unit_path.write_text('[Unit]\nDescription=Native Desktop Widget\nAfter=graphical-session.target\n\n[Service]\nType=simple\nExecStart=' + quoted(binary) + ' ' + kind + '\nRestart=on-failure\nRestartSec=15\nEnvironment=NO_AT_BRIDGE=1\nEnvironment=GIO_USE_VFS=local\nUMask=0077\n\n[Install]\nWantedBy=default.target\n')
            dropin=HOME/'.config/systemd/user'/(unit+'.d')/'60-native-interface.conf'
            record(dropin)
            dropin.parent.mkdir(parents=True,exist_ok=True)
            dropin.write_text('[Service]\nExecStart=\nExecStart=' + quoted(binary) + ' ' + kind + '\n')
        service('daemon-reload')
        for unit in active:
            service('start',unit)
        print('Rust interfaces installed; previous running/stopped states preserved.')
        print('Rollback: python3 ' + str(ROOT/'install_native.py') + ' --rollback ' + str(manifest))
    except Exception:
        if manifest.exists():
            restore(manifest)
        raise


if __name__ == '__main__':
    main()
