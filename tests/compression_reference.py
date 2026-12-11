"""Independent libzstd/OpenSSL reference checks; not Rust execution. Linux libzstd required."""
import ctypes as c, ctypes.util, struct, unittest, random
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives import hashes
from cryptography.exceptions import InvalidTag
from reference_vectors import MAX, seal, open_object
KEY=bytes([3])*32; REPO=bytes([4])*16
z=c.CDLL(ctypes.util.find_library('zstd') or 'libzstd.so.1')
def bind(name,restype,args):
    f=getattr(z,name);f.restype=restype;f.argtypes=args;return f
compress_bound=bind('ZSTD_compressBound',c.c_size_t,[c.c_size_t])
compress=bind('ZSTD_compress',c.c_size_t,[c.c_void_p,c.c_size_t,c.c_void_p,c.c_size_t,c.c_int])
decompress=bind('ZSTD_decompress',c.c_size_t,[c.c_void_p,c.c_size_t,c.c_void_p,c.c_size_t])
frame_size=bind('ZSTD_findFrameCompressedSize',c.c_size_t,[c.c_void_p,c.c_size_t])
content_size=bind('ZSTD_getFrameContentSize',c.c_ulonglong,[c.c_void_p,c.c_size_t])
is_error=bind('ZSTD_isError',c.c_uint,[c.c_size_t])
def frame(raw):
    out=c.create_string_buffer(compress_bound(len(raw)));n=compress(out,len(out),raw,len(raw),3)
    if is_error(n):raise ValueError('compress')
    return out.raw[:n]
def compressed_key(instance):
    return HKDF(algorithm=hashes.SHA256(),length=32,salt=REPO,info=b'migrasoft/poc/compressed/v1/'+instance).derive(KEY)
def wrap(payload,instance=bytes([5])*32):
    h=b'MPC1'+REPO+instance+struct.pack('>I',len(payload))
    return h+AESGCM(compressed_key(instance)).encrypt(bytes(12),payload,h)
def decode(blob):
    if blob.startswith(b'MPO1'):return open_object(KEY,REPO,blob)
    if not 72<=len(blob)<=MAX+72 or blob[:4]!=b'MPC1' or blob[4:20]!=REPO:raise ValueError('envelope')
    if struct.unpack('>I',blob[52:56])[0]!=len(blob)-72:raise ValueError('envelope length')
    payload=AESGCM(compressed_key(blob[20:52])).decrypt(bytes(12),blob[56:],blob[:56])
    if len(payload)<4:raise ValueError('payload')
    expected=struct.unpack('>I',payload[:4])[0];f=payload[4:]
    if not 1024<=expected<=MAX or len(payload)+64>expected or len(f)<5 or f[:4]!=bytes.fromhex('28b52ffd'):raise ValueError('bounds')
    if not f[4]&0x20:
        if len(f)<6:raise ValueError('window')
        base=1<<(10+(f[5]>>3));window=base+base//8*(f[5]&7)
        if window>MAX:raise ValueError('window')
    if content_size(f,len(f))!=expected or frame_size(f,len(f))!=len(f):raise ValueError('frame')
    out=c.create_string_buffer(expected);n=decompress(out,expected,f,len(f))
    if is_error(n) or n!=expected:raise ValueError('decompress')
    return out.raw[:n]
def adaptive(raw):
    f=frame(raw) if len(raw)>=1024 else b''
    if f and len(f)+4+64<=len(raw):return wrap(struct.pack('>I',len(raw))+f)
    return seal(KEY,REPO,bytes([6])*32,raw)
class Tests(unittest.TestCase):
    def test_max_chunk(self):
        raw=b'A'*MAX;b=adaptive(raw);self.assertEqual(b[:4],b'MPC1');self.assertEqual(decode(b),raw);self.assertLess(len(b),len(raw)//10)
    def test_raw_and_incompressible(self):
        for raw in [b'MPC1 arbitrary content',random.Random(7).randbytes(8192)]:
            b=adaptive(raw);self.assertEqual(b[:4],b'MPO1');self.assertEqual(decode(b),raw)
    def test_tamper_every_byte(self):
        blob=adaptive(b'A'*4096)
        for i in range(len(blob)):
            bad=bytearray(blob);bad[i]^=1
            with self.assertRaises((ValueError,InvalidTag)):decode(bytes(bad))
    def test_authenticated_bad_frames(self):
        f=frame(b'A'*4096)
        for size,body in [(MAX+1,f),(4095,f),(4096,f+f),(4096,f[:-1]),(4096,b'junk'),(0,f)]:
            with self.assertRaises(ValueError):decode(wrap(struct.pack('>I',size)+body))
    def test_oversized_window(self):
        # Non-single-segment header advertising a window far above 4 MiB.
        f=bytes.fromhex('28b52ffd00ff')+bytes(8)
        with self.assertRaises(ValueError):decode(wrap(struct.pack('>I',4096)+f))
if __name__=='__main__':unittest.main(verbosity=2)
