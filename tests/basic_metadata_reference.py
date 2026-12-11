"""Independent manifest contract tests, not Rust or Win32 execution."""
import json
import unittest
MASK=0x2027

def validate(metadata):
    if set(metadata) not in ({'created','modified'},{'created','modified','attributes'}):
        raise ValueError('fields')
    if any(type(metadata[k]) is not int or not 0<metadata[k]<1<<63 for k in ('created','modified')):
        raise ValueError('time')
    if 'attributes' in metadata and (type(metadata['attributes']) is not int or metadata['attributes']<0 or metadata['attributes'] & ~MASK):
        raise ValueError('attributes')

def matches(expected, actual):
    validate(expected);validate(actual)
    return all(actual.get(k)==v for k,v in expected.items())

class Tests(unittest.TestCase):
    def test_all_mask_combinations(self):
        for i in range(32):
            flags=sum(b for j,b in enumerate((1,2,4,32,8192)) if i & (1<<j))
            validate(dict(created=1,modified=2,attributes=flags))
    def test_invalid_attributes(self):
        for a in (16,128,1024,2048,16384,-1,1<<32,True,'1',1.5):
            with self.assertRaises(ValueError):validate(dict(created=1,modified=2,attributes=a))
    def test_legacy_comparison_ignores_attributes(self):
        raw='{"created":1,"modified":2}';old=json.loads(raw)
        self.assertEqual(json.dumps(old,separators=(',',':')),raw)
        self.assertTrue(matches(old,dict(created=1,modified=2,attributes=2)))
    def test_zero_mask_distinct_from_missing(self):
        self.assertFalse(matches(dict(created=1,modified=2,attributes=0),dict(created=1,modified=2,attributes=2)))
        self.assertTrue(matches(dict(created=1,modified=2,attributes=0),dict(created=1,modified=2,attributes=0)))
    def test_mutation_detected(self):
        original=dict(created=1,modified=2,attributes=0x2027)
        for b in (1,2,4,32,8192):
            self.assertFalse(matches(original,dict(original,attributes=original['attributes']^b)))
if __name__=='__main__':unittest.main(verbosity=2)
