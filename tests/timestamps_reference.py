"""Independent metadata contract tests; not Windows or Rust execution."""
import json
import unittest

MAX_TIME = (1 << 63) - 1

def validate(t):
    if set(t) != {'created', 'modified'} or not all(type(v) is int and 0 < v <= MAX_TIME for v in t.values()):
        raise ValueError('invalid FILETIME')

class Tests(unittest.TestCase):
    def test_invalid_values(self):
        for v in (0,-1,1<<63,(1<<64)-1,1.5,True,'1'):
            with self.assertRaises(ValueError): validate({'created':v,'modified':1})
    def test_integer_roundtrip(self):
        t={'created':133900000000000001,'modified':133900000000000009}
        validate(t); self.assertEqual(json.loads(json.dumps(t)),t)
    def test_legacy_entry_shape(self):
        raw='{"path":["a"],"directory":true,"size":0,"chunks":[],"digest":""}'
        e=json.loads(raw);self.assertNotIn('times',e);self.assertEqual(json.dumps(e,separators=(',',':')),raw)
    def test_child_before_parent(self):
        entries=[('a',),('a','b'),('a','b','c'),('a','d'),('z',)]
        order=list(reversed(entries))
        for parent in entries:
            for child in entries:
                if child!=parent and child[:len(parent)]==parent:
                    self.assertLess(order.index(child),order.index(parent))
if __name__=='__main__':unittest.main(verbosity=2)
