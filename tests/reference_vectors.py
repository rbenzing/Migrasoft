"""Independent Python reference for POC wire/object format, not a test of Rust code."""
import json, pathlib, struct, unittest, copy
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives import hashes
from cryptography.exceptions import InvalidTag
from argon2.low_level import hash_secret_raw, Type
from jsonschema import Draft202012Validator, ValidationError
ROOT=pathlib.Path(__file__).resolve().parents[1]
MAX=4*1024*1024
ROOTKEY=bytes([1])*32; REPO=bytes([2])*16; INSTANCE=bytes([3])*32; PLAIN=b'Migrasoft POC'
def key(root,repo,instance): return HKDF(algorithm=hashes.SHA256(),length=32,salt=repo,info=b'migrasoft/poc/object/v1/'+instance).derive(root)
def seal(root,repo,instance,plain):
    if len(plain)>MAX: raise ValueError('limit')
    h=b'MPO1'+repo+instance+struct.pack('>I',len(plain));return h+AESGCM(key(root,repo,instance)).encrypt(bytes(12),plain,h)
def open_object(root,repo,blob):
    if not 72<=len(blob)<=MAX+72 or blob[:4]!=b'MPO1' or blob[4:20]!=repo: raise ValueError('format')
    n=struct.unpack('>I',blob[52:56])[0]
    if n>MAX or len(blob)!=72+n: raise ValueError('length')
    return AESGCM(key(root,repo,blob[20:52])).decrypt(bytes(12),blob[56:],blob[:56])
def password(): return hash_secret_raw(b'test password',bytes([5])*16,3,65536,1,32,Type.ID,19)
def read_frame(blob):
    if len(blob)<16:raise ValueError('short')
    v,k,n,s=struct.unpack('>HHIQ',blob[:16]);lim=MAX+128 if k==7 else 1024*1024
    if v!=1 or not 1<=k<=12 or n>lim or len(blob)!=16+n:raise ValueError('frame')
    return k,s,blob[16:]
class Reference(unittest.TestCase):
    def test_object_vector(self):
        blob=seal(ROOTKEY,REPO,INSTANCE,PLAIN);self.assertEqual(blob.hex(),(ROOT/'fixtures/object-vector.hex').read_text().strip());self.assertEqual(open_object(ROOTKEY,REPO,blob),PLAIN)
    def test_tamper_all_bytes(self):
        blob=seal(ROOTKEY,REPO,INSTANCE,PLAIN)
        for i in range(len(blob)):
            with self.subTest(i=i):
                bad=bytearray(blob);bad[i]^=1
                with self.assertRaises((InvalidTag,ValueError)):open_object(ROOTKEY,REPO,bytes(bad))
    def test_wrong_key(self):
        with self.assertRaises(InvalidTag):open_object(bytes(32),REPO,seal(ROOTKEY,REPO,INSTANCE,PLAIN))
    def test_lengths(self):
        blob=seal(ROOTKEY,REPO,INSTANCE,PLAIN)
        for bad in [blob[:-1],blob+b'0',b'',blob[:52]+bytes([255])*4+blob[56:]]:
            with self.assertRaises(ValueError):open_object(ROOTKEY,REPO,bad)
        with self.assertRaises(ValueError):seal(ROOTKEY,REPO,INSTANCE,bytes(MAX+1))
    def test_password_vector(self):self.assertEqual(password().hex(),(ROOT/'fixtures/password-vector.hex').read_text().strip())
    def test_frame_vector(self):self.assertEqual(read_frame(bytes.fromhex('00010001000000030000000000000007616263')),(1,7,b'abc'))
    def test_malformed_frames(self):
        for h in [b'',struct.pack('>HHIQ',2,1,0,0),struct.pack('>HHIQ',1,99,0,0),struct.pack('>HHIQ',1,1,2**32-1,0),struct.pack('>HHIQ',1,1,1,0)]:
            with self.assertRaises(ValueError):read_frame(h)
    def test_schema(self):
        s=json.loads((ROOT/'schemas/adapter.schema.json').read_text());Draft202012Validator.check_schema(s);v=Draft202012Validator(s);a=json.loads((ROOT/'fixtures/adapter-example.json').read_text());v.validate(a)
        for comp in ['..','a/b','C:','x\\y']:
            b=copy.deepcopy(a);b['dataRules'][0]['relativeComponents']=[comp]
            with self.assertRaises(ValidationError):v.validate(b)
        b=copy.deepcopy(a);b['command']='not allowed'
        with self.assertRaises(ValidationError):v.validate(b)
if __name__=='__main__':unittest.main(verbosity=2)
