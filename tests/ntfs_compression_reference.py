"""Independent metadata and recovery-policy contract; no Rust/NTFS execution."""
import json
import unittest

MASK = 0x2027

def validate(meta, directory=False):
    if not set(meta) <= {'created', 'modified', 'attributes', 'ntfs_compressed'}:
        raise ValueError('unknown metadata')
    if any(type(meta.get(k)) is not int or not 0 < meta[k] < 2**63 for k in ('created', 'modified')):
        raise ValueError('time')
    if 'attributes' in meta and (type(meta['attributes']) is not int or meta['attributes'] < 0 or meta['attributes'] & ~MASK):
        raise ValueError('attributes')
    if 'ntfs_compressed' in meta:
        flag = meta['ntfs_compressed']
        if type(flag) is not bool or directory or 'attributes' not in meta:
            raise ValueError('compression')

def recovery_action(flag, observed, verify_only=False, streams=False):
    if flag is None:
        if observed: raise ValueError('legacy compressed target')
        return 'keep'
    if flag == observed: return 'keep'
    if verify_only or streams: raise ValueError('must not change')
    return 'compress' if flag else 'decompress'

class Tests(unittest.TestCase):
    def test_legacy_bytes(self):
        raw='{"created":1,"modified":2,"attributes":32}'
        obj=json.loads(raw);validate(obj);self.assertEqual(json.dumps(obj,separators=(',',':')),raw)
    def test_bool_distinct_from_integer(self):
        for flag in (True,False): validate(dict(created=1,modified=2,attributes=0,ntfs_compressed=flag))
        for flag in (0,1,'true',[],'false'):
            with self.assertRaises(ValueError): validate(dict(created=1,modified=2,attributes=0,ntfs_compressed=flag))
    def test_reject_unsupported_combinations(self):
        m=dict(created=1,modified=2,attributes=0,ntfs_compressed=True)
        with self.assertRaises(ValueError): validate(m,directory=True)
        m.pop('attributes')
        with self.assertRaises(ValueError): validate(m)
    def test_explicit_storage_transition(self):
        self.assertEqual(recovery_action(True,False),'compress')
        self.assertEqual(recovery_action(False,True),'decompress')
        self.assertEqual(recovery_action(True,True),'keep')
    def test_completed_or_legacy_recovery_never_mutates(self):
        for flag,observed in ((True,False),(False,True),(None,True)):
            with self.assertRaises(ValueError): recovery_action(flag,observed,verify_only=True)
        self.assertEqual(recovery_action(None,False,True),'keep')
    def test_named_streams_do_not_affect_metadata_validity(self):
        # Compression applies to the unnamed stream; named streams are checked and restored separately.
        validate(dict(created=1,modified=2,attributes=0,ntfs_compressed=True))
        self.assertEqual(recovery_action(True,True,streams=True),'keep')
    def test_streams_block_storage_change(self):
        with self.assertRaises(ValueError): recovery_action(False,True,streams=True)
        self.assertEqual(recovery_action(False,False,streams=True),'keep')

if __name__=='__main__': unittest.main(verbosity=2)
