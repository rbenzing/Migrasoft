"""Independent filesystem and recovery contract checks; does not execute Rust."""
import json, os, pathlib, tempfile, unittest
from reference_vectors import seal, open_object
from cryptography.exceptions import InvalidTag
ROOT=b'k'*32; REPO=b'r'*16

def select(entries, choices):
    if len(set(choices)) != len(choices) or not set(choices).issubset(entries): raise ValueError('invalid selection')
    return {p for p in entries if not choices or any(p[:len(c)] == c or (entries[p] and c[:len(p)] == p) for c in choices)}

def authenticate(blob, expected):
    if json.loads(open_object(ROOT, REPO, blob)) != expected: raise ValueError('plan mismatch')

class Recovery(unittest.TestCase):
    def test_file_selection_includes_ancestors_not_siblings(self):
        entries={('a',):True,('a','b'):False,('a','c'):False,('d',):False}
        self.assertEqual(select(entries,[('a','b')]),{('a',),('a','b')})
    def test_directory_and_full_selection(self):
        entries={('a',):True,('a','b'):False,('d',):False}
        self.assertEqual(select(entries,[('a',)]),{('a',),('a','b')});self.assertEqual(select(entries,[]),set(entries))
        for choices in [[('missing',)],[('a',),('a',)]]:
            with self.assertRaises(ValueError):select(entries,choices)
    def test_journal_authenticated_and_destination_bound(self):
        plan={'destination':'C:\\Fixture','generation':'a'*32,'paths':[['a']]}
        data=seal(ROOT,REPO,b'i'*32,json.dumps(plan).encode());authenticate(data,plan)
        with self.assertRaises(ValueError):authenticate(data,dict(plan,destination='D:\\Other'))
        with self.assertRaises(InvalidTag):authenticate(data[:-1]+bytes([data[-1]^1]),plan)
    def test_actual_no_overwrite_publication(self):
        with tempfile.TemporaryDirectory() as root:
            root=pathlib.Path(root);stage=root/'stage';stage.write_bytes(b'new');dest=root/'dest';dest.write_bytes(b'original')
            with self.assertRaises(FileExistsError):os.link(stage,dest)
            self.assertEqual(dest.read_bytes(),b'original')
    def test_actual_publication_survives_stage_unlink(self):
        with tempfile.TemporaryDirectory() as root:
            root=pathlib.Path(root);stage=root/'stage';dest=root/'dest'
            with stage.open('xb') as f:f.write(b'complete');f.flush();os.fsync(f.fileno())
            os.link(stage,dest);stage.unlink();self.assertEqual(dest.read_bytes(),b'complete')
    def test_actual_advisory_lock_released_on_close(self):
        if os.name!='posix':self.skipTest('POSIX reference only')
        import fcntl
        with tempfile.TemporaryDirectory() as root:
            path=pathlib.Path(root)/'lock'
            with path.open('w+b') as first,path.open('r+b') as second:
                fcntl.flock(first,fcntl.LOCK_EX|fcntl.LOCK_NB)
                with self.assertRaises(BlockingIOError):fcntl.flock(second,fcntl.LOCK_EX|fcntl.LOCK_NB)
                first.close();fcntl.flock(second,fcntl.LOCK_EX|fcntl.LOCK_NB)
if __name__=='__main__':unittest.main(verbosity=2)
