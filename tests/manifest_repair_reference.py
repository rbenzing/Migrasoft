"""Independent encrypted donor and publication contract checks; not Rust execution."""
import hashlib, hmac, json, os, pathlib, tempfile, unittest
from cryptography.exceptions import InvalidTag
from reference_vectors import seal, open_object, ROOTKEY, REPO
ID='a'*32
PAYLOAD=b'fixture content'
OID=hashlib.sha256(PAYLOAD).hexdigest() # reference fixture identity only, Rust uses keyed BLAKE3
MANIFEST={'id':ID,'chunk':OID,'digest':OID}

def enc(data):return seal(ROOTKEY,REPO,os.urandom(32),data)
def dec(blob):return open_object(ROOTKEY,REPO,blob)
def digest(blob):return hashlib.sha256(blob).hexdigest() if blob is not None else None
def read(p):return p.read_bytes() if p.exists() else None

def preview(target,donor,ident):
    if ident!=ID or target==donor or (target/'retired'/ident).exists():raise ValueError('identity or retired generation')
    old=read(target/'commits'/ident)
    if old is not None:
        try:dec(old)
        except (InvalidTag,ValueError):pass
        else:raise ValueError('authenticated target')
    m=(donor/'commits'/ident).read_bytes();g=json.loads(dec(m))
    if g['id']!=ident or g['chunk']!=OID:raise ValueError('wrong manifest')
    chunk=(donor/'objects'/OID).read_bytes()
    if digest(dec(chunk))!=g['digest']:raise ValueError('wrong donor content')
    current=read(target/'objects'/OID)
    token=hmac.new(ROOTKEY,json.dumps([str(target),str(donor),ident,digest(old),digest(m),digest(current),digest(chunk)]).encode(),hashlib.sha256).hexdigest()
    return token,old,m,current,chunk

def publish(p,data):
    with p.open('xb') as f:f.write(data);f.flush();os.fsync(f.fileno())

def repair(target,donor,ident,approval,confirmed):
    if not confirmed:raise ValueError('consent')
    token,old,manifest,current,chunk=preview(target,donor,ident)
    if token!=approval:raise ValueError('stale')
    p=target/'objects'/OID
    valid=False
    if current is not None:
        try:valid=digest(dec(current))==OID
        except (ValueError,InvalidTag):pass
    if not valid:
        if current is not None:publish(target/'quarantine'/'chunk',current);p.unlink()
        publish(p,chunk)
    if digest(dec(p.read_bytes()))!=OID:raise ValueError('target verification')
    dest=target/'commits'/ident
    if old is not None:publish(target/'quarantine'/'manifest',old);dest.unlink()
    publish(dest,manifest)
    return json.loads(dec(dest.read_bytes()))

class Contract(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        root=pathlib.Path(self.temp.name);self.t=root/'target';self.d=root/'donor'
        for r in [self.t,self.d]:
            for sub in ['commits','objects','retired','quarantine']:(r/sub).mkdir(parents=True)
        (self.d/'commits'/ID).write_bytes(enc(json.dumps(MANIFEST).encode()));(self.d/'objects'/OID).write_bytes(enc(PAYLOAD))
    def approval(self):return preview(self.t,self.d,ID)[0]
    def test_recover_missing_manifest_and_chunk(self):
        self.assertEqual(repair(self.t,self.d,ID,self.approval(),True),MANIFEST);self.assertEqual(dec((self.t/'objects'/OID).read_bytes()),PAYLOAD)
    def test_quarantine_corrupt_data(self):
        (self.t/'commits'/ID).write_bytes(b'bad manifest');(self.t/'objects'/OID).write_bytes(b'bad chunk');repair(self.t,self.d,ID,self.approval(),True)
        self.assertEqual((self.t/'quarantine'/'manifest').read_bytes(),b'bad manifest');self.assertEqual((self.t/'quarantine'/'chunk').read_bytes(),b'bad chunk')
    def test_authenticated_unknown_schema_refused(self):
        (self.t/'commits'/ID).write_bytes(enc(b'future version'))
        with self.assertRaises(ValueError):self.approval()
    def test_retired_target_refused(self):
        (self.t/'retired'/ID).write_bytes(b'anything')
        with self.assertRaises(ValueError):self.approval()
    def test_stale_preview_and_unapproved(self):
        a=self.approval()
        with self.assertRaises(ValueError):repair(self.t,self.d,ID,a,False)
        (self.t/'commits'/ID).write_bytes(b'changed')
        with self.assertRaises(ValueError):repair(self.t,self.d,ID,a,True)
        self.assertEqual((self.t/'commits'/ID).read_bytes(),b'changed')
    def test_wrong_donor_content_blocks_publication(self):
        (self.d/'objects'/OID).write_bytes(enc(b'wrong content'))
        with self.assertRaises(ValueError):self.approval()
        self.assertFalse((self.t/'commits'/ID).exists())
if __name__=='__main__':unittest.main(verbosity=2)
