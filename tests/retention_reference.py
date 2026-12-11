"""Independent retention model and local filesystem semantics; not Rust execution."""
import hashlib
import pathlib
import tempfile
import unittest

def preview(active, retired, keep):
    if not 1 <= keep <= 10000 or set(active) & set(retired):
        raise ValueError('invalid policy or duplicate generation')
    # Model the production ordering and exact-state binding (not a BLAKE3 wire vector).
    rows = sorted(active, key=lambda k: (active[k][0], k), reverse=True)
    h = hashlib.sha256(repr((keep, sorted(active.items()), sorted(retired.items()))).encode()).hexdigest()
    return rows[keep:], h

def references(active, retired):
    return set().union(*(set(x[1]) for x in [*active.values(), *retired.values()]))

class Tests(unittest.TestCase):
    def test_policy_keeps_newest(self):
        active={'a':(1,['x']), 'b':(2,['y']), 'c':(3,['z'])}
        self.assertEqual(preview(active,{},2)[0],['a'])
        self.assertEqual(preview(active,{},3)[0],[])
        with self.assertRaises(ValueError): preview(active,{},0)
    def test_stale_and_changed_policy(self):
        a={'a':(1,['x']), 'b':(2,['y'])}
        _,h=preview(a,{},1)
        self.assertNotEqual(h,preview(a,{},2)[1])
        self.assertNotEqual(h,preview({**a,'c':(3,['z'])},{},1)[1])
        self.assertNotEqual(h,preview({'a':(1,['x']),'b':(2,['q'])},{},1)[1])
    def test_duplicate_commit_refused(self):
        with self.assertRaises(ValueError): preview({'a':(1,[])},{'a':(1,[])},1)
    def test_retired_and_shared_chunks_reachable(self):
        active={'a':(1,['x','shared']), 'b':(2,['y','shared'])}
        expected=references(active,{})
        retired={'a':active.pop('a')}
        self.assertEqual(references(active,retired),expected)
        self.assertEqual({'x','y','shared','orphan'}-expected,{'orphan'})
    def test_real_local_rename_and_reactivation(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d); active=root/'commits'; retired=root/'retired'; objects=root/'objects'
            for p in (active,retired,objects): p.mkdir()
            (active/'id').write_bytes(b'opaque commit'); (objects/'chunk').write_bytes(b'opaque chunk')
            (active/'id').rename(retired/'id')
            self.assertFalse((active/'id').exists()); self.assertEqual((retired/'id').read_bytes(),b'opaque commit')
            self.assertEqual((objects/'chunk').read_bytes(),b'opaque chunk')
            (retired/'id').rename(active/'id'); self.assertEqual((active/'id').read_bytes(),b'opaque commit')
if __name__=='__main__': unittest.main(verbosity=2)
