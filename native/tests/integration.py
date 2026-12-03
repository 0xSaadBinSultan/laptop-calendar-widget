#!/usr/bin/env python3
"""Exercise native widgets in an isolated X server with synthetic data only."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

BINARY = Path(sys.argv[1] if len(sys.argv)>1 else 'target/release/laptop-native-widgets').resolve(strict=True)
WORKER = Path(__file__).resolve().parent.parent/'rust_sync_worker.py'


def run(*args):
    result=subprocess.run(['xvfb-run','-a','-s','-screen 0 1280x960x24',str(BINARY),*map(str,args)],capture_output=True,text=True,timeout=20,env=dict(os.environ,NO_AT_BRIDGE='1',GIO_USE_VFS='local'))
    if result.returncode:
        raise AssertionError(result.stdout + result.stderr)
    if any(word in result.stderr for word in ['CRITICAL','WARNING','panicked']):
        raise AssertionError(result.stderr)
    return result.stdout


with tempfile.TemporaryDirectory(prefix='native-widgets-test-') as temporary:
    root=Path(temporary)
    today=datetime.date.today();end=today+datetime.timedelta(days=1)
    stamp=datetime.datetime.now(datetime.timezone.utc).isoformat()
    (root/'config.json').write_text(json.dumps({'timezone':'America/New_York','github':'sample','codeforces':'sample','leetcode':'sample'}))
    calendar={'updated':stamp,'events':[{'title':'Practice Dijkstra','start':str(today),'end':str(end),'all_day':True},{'title':'Completed task','type':'task','completed':True,'start':str(today),'end':str(end),'all_day':True}],'undated_tasks':[{'title':'Plan study','type':'task'}]}
    for kind in ['calendar','github','codeforces','leetcode']:
        data=calendar if kind=='calendar' else {'year':today.year,'username':'sample','updated':stamp,'total':7,'unit':'contributions','cells':{str(today):{'count':7,'level':3}},'problems':{'solved':4,'available':100,'difficulty':{'Easy':{'solved':4,'available':100}}}}
        cache=root/(kind+'-cache.json');cache.write_text(json.dumps(data));before=cache.read_bytes()
        (root/(kind+'-position.json')).write_text(json.dumps({'x':20,'y':20,'width':400 if kind=='calendar' else 464,'height':560 if kind=='calendar' else 192}))
        text=run(kind,'--offline','--data-root',root,'--self-test','--preview',root/(kind+'.png'))
        assert 'Self-test passed' in text
        assert cache.read_bytes()==before
        assert (root/(kind+'.png')).stat().st_size>1000
    shutil.copy2(WORKER,root/'rust_sync_worker.py')
    fake="""import json
from pathlib import Path
ROOT=Path(__file__).parent
def synchronize(provider='calendar'):
    path=ROOT/(provider+'-cache.json')
    data=json.loads(path.read_text())
    data['worker_test']='complete'
    path.write_text(json.dumps(data))
    return data
"""
    (root/'backend.py').write_text(fake)
    for kind in ['calendar','github']:
        run(kind,'--data-root',root,'--backend-root',root,'--quit-after','3')
        assert json.loads((root/(kind+'-cache.json')).read_text())['worker_test']=='complete'
    before=(root/'calendar-cache.json').read_bytes()
    (root/'backend.py').write_text("raise RuntimeError('unavailable test adapter')\n")
    shutil.rmtree(root/'__pycache__',ignore_errors=True)
    run('calendar','--data-root',root,'--backend-root',root,'--quit-after','3')
    assert (root/'calendar-cache.json').read_bytes()==before
print('Passed: four GUI modes, cache preservation, private geometry, previews, worker success and offline fallback.')
