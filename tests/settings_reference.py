"""Independent reference tests for fixed preference encoding, not Rust execution."""
import unittest, struct, json

def decode(data,kind,low,high):
    try:
        if kind=='dword':
            if len(data)!=4: return None
            n=struct.unpack('<I',data)[0]
        else:
            if not 4<=len(data)<=24 or len(data)%2: return None
            s=data.decode('utf-16-le')
            if not s.endswith('\0') or not s[:-1] or any(c not in '0123456789' for c in s[:-1]):return None
            n=int(s[:-1])
        return n if low<=n<=high else None
    except (ValueError,UnicodeError): return None

class Preferences(unittest.TestCase):
    def test_dword_ranges(self):
        for i in range(256):self.assertEqual(decode(struct.pack('<I',i),'dword',0,1),i if i<=1 else None)
    def test_utf16_ranges(self):
        for i in range(100):self.assertEqual(decode((str(i)+'\0').encode('utf-16-le'),'string',1,20),i if 1<=i<=20 else None)
    def test_malformed_encodings(self):
        for data in [b'',b'1',b'1\x00',b'1\x00\x00\x00\x00\x00',b'\xff\xff\x00\x00',b'1\x00\x00\x002\x00\x00\x00']:
            self.assertIsNone(decode(data,'string',1,20))
    def test_canonical_decimal_rollback(self):
        for n in range(32):
            raw=(str(n)+'\0').encode('utf-16-le')
            self.assertEqual(decode(raw,'string',0,31),n)
            self.assertEqual((str(decode(raw,'string',0,31))+'\0').encode('utf-16-le'),raw)
        raw='01\0'.encode('utf-16-le')
        self.assertEqual(decode(raw,'string',0,31),1)
        self.assertNotEqual(raw,'1\0'.encode('utf-16-le'))
    def test_filetime_precision(self):
        # Decimal strings round-trip values exceeding IEEE-754 exact integer precision.
        value=133800000000000001
        self.assertEqual(int(json.loads(json.dumps({'filetime':str(value)}))['filetime']),value)
if __name__=='__main__':unittest.main(verbosity=2)
