"""Independent TOKEN_PRIVILEGES record layout checks, not a Windows token test."""
import struct, unittest

def parse(raw):
    if len(raw)<4: raise ValueError('header')
    n,=struct.unpack_from('<I',raw)
    if n>4096 or len(raw)!=4+12*n: raise ValueError('size')
    out={}
    for low,high,flags in struct.iter_unpack('<IiI',raw[4:]):
        if (low,high) in out: raise ValueError('duplicate')
        out[low,high]=flags
    return out

class TokenRecords(unittest.TestCase):
    def test_empty(self): self.assertEqual(parse(struct.pack('<I',0)),{})
    def test_luid_and_flags(self): self.assertEqual(parse(struct.pack('<IIiI',1,7,-1,2)),{(7,-1):2})
    def test_invalid_lengths(self):
        raw=struct.pack('<IIiI',1,7,-1,2)
        for n in range(len(raw)):
            with self.assertRaises(ValueError):parse(raw[:n])
        for b in [raw+b'x',struct.pack('<I',4097)]:
            with self.assertRaises(ValueError):parse(b)
    def test_duplicate(self):
        with self.assertRaises(ValueError):parse(struct.pack('<I',2)+struct.pack('<IiI',7,-1,2)*2)
if __name__=='__main__':unittest.main(verbosity=2)
