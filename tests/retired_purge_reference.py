"""Independent model of the two-stage retired purge policy; not Rust execution."""
import hashlib
import hmac
import pathlib
import tempfile
import unittest


def preview(root, active, retired, objects, target):
    if not active or target not in retired or set(active) & set(retired):
        raise ValueError('invalid commit sets')
    refs = set().union(*active.values(), *retired.values())
    if not refs <= objects.keys():
        raise ValueError('missing referenced object')
    surviving = set().union(*active.values(), *(r for k, r in retired.items() if k != target))
    unique = sorted(retired[target] - surviving)
    state = (str(root), target, sorted((k, sorted(v)) for k,v in active.items()),
             sorted((k, sorted(v)) for k,v in retired.items()),
             [(k, hashlib.sha256(objects[k]).hexdigest()) for k in unique])
    return unique, hmac.new(b'reference-key', repr(state).encode(), hashlib.sha256).hexdigest()


def purge(root, active, retired, objects, target, typed, approved):
    _, current = preview(root, active, retired, objects, target)
    if target != typed or not hmac.compare_digest(current, approved):
        raise ValueError('approval mismatch')
    (root/'retired'/target).unlink()
    del retired[target]


class Tests(unittest.TestCase):
    def test_shared_references_and_only_target_removed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            for p in ['retired', 'objects']:
                (root/p).mkdir()
            a = {'a': {'shared', 'a'}}
            r = {'b': {'shared', 'b', 'other'}, 'c': {'other', 'c'}}
            o = {k:k.encode() for k in ('shared','a','b','c','other')}
            for k,v in o.items():
                (root/'objects'/k).write_bytes(v)
            for k in r:
                (root/'retired'/k).write_bytes(k.encode())
            unique, approval = preview(root,a,r,o,'b')
            self.assertEqual(unique,['b'])
            purge(root,a,r,o,'b','b',approval)
            self.assertEqual(set(x.name for x in (root/'retired').iterdir()),{'c'})
            self.assertEqual(set(x.name for x in (root/'objects').iterdir()),set(o))
            self.assertEqual(set(o) - set().union(*a.values(),*r.values()),{'b'})
    def test_target_must_be_retired_and_active_must_remain(self):
        for a,r,target in [({}, {'b':set()},'b'),({'a':set()},{},'a'),({'a':set()},{'a':set()},'a')]:
            with self.assertRaises(ValueError): preview('/repo',a,r,{},target)
    def test_approval_binds_repository_target_and_commits(self):
        a={'a':{'x'}};r={'b':{'y'},'c':{'z'}};o={k:k.encode() for k in 'xyz'}
        old=preview('/repo',a,r,o,'b')[1]
        self.assertNotEqual(old,preview('/copy',a,r,o,'b')[1])
        self.assertNotEqual(old,preview('/repo',a,r,o,'c')[1])
        self.assertNotEqual(old,preview('/repo',dict(a,d={'y'}),r,o,'b')[1])
        self.assertNotEqual(old,preview('/repo',a,r,dict(o,y=b'changed'),'b')[1])
    def test_missing_object_blocks_purge(self):
        with self.assertRaises(ValueError): preview('/repo',{'a':{'x'}},{'b':{'y'}},{'y':b'y'},'b')
    def test_wrong_typed_id_or_stale_approval_leaves_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);(root/'retired').mkdir();file=root/'retired'/'b';file.write_bytes(b'opaque')
            a={'a':{'x'}};r={'b':{'y'}};o={'x':b'x','y':b'y'}
            approval=preview(root,a,r,o,'b')[1]
            for typed,token in [('a',approval),('b','stale')]:
                with self.assertRaises(ValueError):purge(root,a,r,o,'b',typed,token)
                self.assertEqual(file.read_bytes(),b'opaque')

if __name__=='__main__': unittest.main(verbosity=2)
