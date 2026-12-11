"""Independent bounded FILE_STREAM_INFO format checks; not native Windows tests."""
import struct, unittest

def entry(name, size=0, next_offset=0):
    b=name.encode('utf-16-le'); raw=struct.pack('<IIqq',next_offset,len(b),size,4096)+b
    return raw.ljust(next_offset,b'\0') if next_offset else raw

def parse(b):
    if not 24<=len(b)<=1024*1024: raise ValueError('buffer')
    at=0; seen=set(); out=[]
    while True:
        if len(b)-at<24 or len(out)>=4096: raise ValueError('header')
        nxt,n,size,allocation=struct.unpack_from('<IIqq',b,at)
        end=24+n
        if not n or n%2 or end>len(b)-at or min(size,allocation)<0: raise ValueError('bounds')
        if nxt and (nxt%8 or nxt<end or nxt>len(b)-at-24): raise ValueError('offset')
        name=b[at+24:at+end].decode('utf-16-le')
        if not name.startswith(':') or '\0' in name or name.upper() in seen: raise ValueError('name')
        seen.add(name.upper());out.append((name,size,allocation))
        if not nxt:return out
        at+=nxt

class StreamRecords(unittest.TestCase):
    def test_multiple(self):
        self.assertEqual(parse(entry('::$DATA',12,40)+entry(':extra:$DATA',7)),[('::$DATA',12,4096),(':extra:$DATA',7,4096)])
    def test_prefixes(self):
        raw=entry(':extra:$DATA',7)
        for n in range(len(raw)):
            with self.assertRaises(ValueError):parse(raw[:n])
    def test_bad_offsets(self):
        for v in [1,24,32,48,0xfffffff8]:
            with self.assertRaises(ValueError):parse(struct.pack('<I',v)+entry('::$DATA')[4:])
    def test_duplicate(self):
        with self.assertRaises(ValueError):parse(entry('::$DATA',0,40)+entry('::$data'))
    def test_invalid_names_sizes(self):
        for raw in [entry(''),entry('a'),entry(':x\0:$DATA'),entry('::$DATA',-1),struct.pack('<IIqq',0,2,0,0)+b'\x00\xd8']:
            with self.assertRaises(ValueError):parse(raw)
if __name__=='__main__':unittest.main(verbosity=2)
