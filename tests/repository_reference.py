"""Independent MR01/MA01 framing and key-wrap checks, not execution of Rust."""
import io, struct, unittest
from reference_vectors import seal, open_object, MAX
from argon2.low_level import hash_secret_raw, Type
from cryptography.exceptions import InvalidTag
ROOT=bytes([7])*32; REPO=bytes([8])*16; SALT=bytes([9])*16; RECOVERY=bytes([10])*32
PASSWORD=b'fixture password only'
def derive(p): return hash_secret_raw(p,SALT,3,65536,1,32,Type.ID,19)
def header(recovery=True):
    return b'MR01'+REPO+SALT+seal(derive(PASSWORD),REPO,bytes([11])*32,ROOT)+bytes([recovery])+(seal(RECOVERY,REPO,bytes([12])*32,ROOT) if recovery else b'')
def unlock(h,key,recover=False):
    if len(h) not in (141,245) or h[:4]!=b'MR01' or h[140] not in (0,1) or len(h)!=141+104*h[140]: raise ValueError('header')
    if recover and not h[140]: raise ValueError('no recovery')
    if not recover: key=hash_secret_raw(key,h[20:36],3,65536,1,32,Type.ID,19)
    k=open_object(key,h[4:20],h[141:] if recover else h[36:140]);
    if len(k)!=32: raise ValueError('key')
    return k
def record(b): return struct.pack('>I',len(b))+b
def exact(r,n):
    b=r.read(n)
    if len(b)!=n:raise ValueError('truncated')
    return b
def read_record(r,limit):
    n=struct.unpack('>I',exact(r,4))[0]
    if n>limit:raise ValueError('oversize')
    return exact(r,n)
def parse_empty(blob):
    r=io.BytesIO(blob)
    if exact(r,4)!=b'MA01':raise ValueError('magic')
    h=read_record(r,245);key=unlock(h,PASSWORD);gid=exact(r,32)
    commit=open_object(key,h[4:20],read_record(r,MAX+72))
    if exact(r,4)!=bytes(4) or exact(r,4)!=b'MEND' or r.read(1):raise ValueError('completion')
    return gid,commit
class Tests(unittest.TestCase):
    def test_header_key_wrap(self):
        h=header();self.assertEqual(len(h),245);self.assertEqual(unlock(h,PASSWORD),ROOT);self.assertEqual(unlock(h,RECOVERY,True),ROOT)
        h=header(False);self.assertEqual(len(h),141);self.assertEqual(unlock(h,PASSWORD),ROOT)
        with self.assertRaises(ValueError):unlock(h,RECOVERY,True)
    def test_wrong_secret(self):
        h=header()
        with self.assertRaises(InvalidTag):unlock(h,b'wrong')
        with self.assertRaises(InvalidTag):unlock(h,bytes(32),True)
    def test_bad_header(self):
        h=header()
        for bad in (h[:-1],h+b'0',b'',h[:140]+b'\x02'+h[141:],b'bad!'+h[4:]):
            with self.assertRaises(ValueError):unlock(bad,PASSWORD)
    def test_wrap_tampering(self):
        h=bytearray(header());h[139]^=1
        with self.assertRaises(InvalidTag):unlock(bytes(h),PASSWORD)
    def test_empty_archive_framing(self):
        h=header(False);gid=b'a'*32;commit=b'{"entries":[]}'
        b=b'MA01'+record(h)+gid+record(seal(ROOT,REPO,bytes([13])*32,commit))+bytes(4)+b'MEND'
        self.assertEqual(parse_empty(b),(gid,commit))
        for bad in (b[:-1],b+b'0',b[:4]+bytes([255])*4+b[8:],b'bad!'+b[4:]):
            with self.assertRaises(ValueError):parse_empty(bad)
    def test_record_bounds(self):
        for bad in (bytes([255])*4,b'\x00\x00\x00\x02a',b''):
            with self.assertRaises(ValueError):read_record(io.BytesIO(bad),245)
if __name__=='__main__':unittest.main(verbosity=2)
