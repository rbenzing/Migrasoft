"""Independent Linux locking and cleanup model; not execution of the Rust implementation."""
import fcntl
import hashlib
import hmac
import pathlib
import subprocess
import sys
import tempfile
import unittest

MARKER = b'Migrasoft repository coordination v1\n'

def plan(active, retired, objects, path='/repo'):
    if set(active) & set(retired):
        raise ValueError('duplicate commits')
    refs = set().union(*active.values(), *retired.values())
    if not refs <= objects.keys() or any(not k.isalnum() for k in objects):
        raise ValueError('missing or unexpected entry')
    candidates = sorted((k, hashlib.sha256(v).hexdigest()) for k, v in objects.items() if k not in refs)
    commits = tuple(tuple((k, sorted(v)) for k,v in sorted(d.items())) for d in (active,retired))
    return candidates, hmac.digest(b'reference-key', repr((path, commits, candidates)).encode(), 'sha256')

class Tests(unittest.TestCase):
    def test_shared_reader_blocks_writer_across_processes(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp)/'writer.lock'; path.write_bytes(MARKER)
            child = 'import fcntl,sys; f=open(sys.argv[1],"r+b"); fcntl.flock(f,int(sys.argv[2])|fcntl.LOCK_NB)'
            with path.open('r+b') as f:
                fcntl.flock(f, fcntl.LOCK_SH)
                self.assertEqual(subprocess.run([sys.executable,'-c',child,str(path),str(fcntl.LOCK_SH)],capture_output=True).returncode,0)
                self.assertNotEqual(subprocess.run([sys.executable,'-c',child,str(path),str(fcntl.LOCK_EX)],capture_output=True).returncode,0)
            self.assertEqual(subprocess.run([sys.executable,'-c',child,str(path),str(fcntl.LOCK_EX)],capture_output=True).returncode,0)
            self.assertEqual(path.read_bytes(),MARKER)
    def test_process_exit_releases_lock_without_unlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=pathlib.Path(tmp)/'writer.lock';path.write_bytes(MARKER)
            child='import fcntl,sys,time; f=open(sys.argv[1],"r+b"); fcntl.flock(f,fcntl.LOCK_EX); print("locked",flush=True);time.sleep(60)'
            proc=subprocess.Popen([sys.executable,'-c',child,str(path)],stdout=subprocess.PIPE,text=True)
            try:
                self.assertEqual(proc.stdout.readline().strip(),'locked')
                with path.open('r+b') as f:
                    with self.assertRaises(BlockingIOError):fcntl.flock(f,fcntl.LOCK_SH|fcntl.LOCK_NB)
            finally:
                proc.kill();proc.communicate(timeout=5)
            with path.open('r+b') as f:fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB)
            self.assertEqual(path.read_bytes(),MARKER)
    def test_retired_and_shared_references_protected(self):
        active={'a':{'x','shared'}};retired={'b':{'y','shared'}};objects={k:k.encode() for k in ('x','y','shared','orphan')}
        self.assertEqual([k for k,_ in plan(active,retired,objects)[0]],['orphan'])
    def test_changed_candidate_or_commit_or_path_invalidates_approval(self):
        a={'a':{'x'}};o={'x':b'x','y':b'y'};old=plan(a,{},o)[1]
        self.assertNotEqual(old,plan(a,{},dict(o,y=b'changed'))[1]);self.assertNotEqual(old,plan(a,{},o,'/copy')[1]);self.assertNotEqual(old,plan({'a':{'x','y'}},{},o)[1])
    def test_missing_or_pending_or_duplicate_rejected(self):
        for a,r,o in [({'a':{'x'}},{},{}),({}, {}, {'.pending':b'x'}),({'a':set()},{'a':set()}, {})]:
            with self.assertRaises(ValueError):plan(a,r,o)

if __name__=='__main__':unittest.main(verbosity=2)
