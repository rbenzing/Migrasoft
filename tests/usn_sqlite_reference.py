"""Independent layout and SQLite restore fixtures; not Rust/Win32 execution."""
import hashlib, os, pathlib, sqlite3, struct, tempfile, unittest

def query(data):
    if not 56 <= len(data) <= 1048576: raise ValueError('size')
    ident,first,nxt,lowest,maximum,capacity,delta=struct.unpack_from('<QqqqqQQ',data)
    if not 0<=first<=nxt<=maximum or not 0<=lowest<=nxt or not capacity or not delta: raise ValueError('window')
    return ident,max(first,lowest),nxt

def page(data,start):
    if not 8<=len(data)<=1048576: raise ValueError('size')
    nxt,=struct.unpack_from('<q',data); pos=8; prev=None; records=[]
    if nxt<start: raise ValueError('cursor')
    while pos<len(data):
        if len(data)-pos<60: raise ValueError('short record')
        size,major,minor,fid,parent,usn,_,reason,_,_,attrs,n,off=struct.unpack_from('<IHHQQqqIIIIHH',data,pos)
        if size<60 or size%8 or size>len(data)-pos or (major,minor)!=(2,0) or not n or n%2 or off<60 or off%2 or off+n>size: raise ValueError('record')
        if not start<=usn<nxt or (prev is not None and usn<=prev): raise ValueError('order')
        name=data[pos+off:pos+off+n].decode('utf-16-le',errors='strict')
        if '\0' in name: raise ValueError('name')
        records.append((fid,parent,usn,reason,attrs,name));prev=usn;pos+=size
    return nxt,records

def record(usn=20,name='A'):
    raw=name.encode('utf-16-le');size=(60+len(raw)+7)//8*8
    return struct.pack('<IHHQQqqIIIIHH',size,2,0,42,3,usn,0,1,0,0,32,len(raw),60)+raw+b'\0'*(size-60-len(raw))

def recover(src,dest,expected):
    dest.mkdir();pending=dest/'snapshot.pending';out=dest/'restored.sqlite3'
    data=src.read_bytes();pending.write_bytes(data)
    if hashlib.sha256(data).hexdigest()!=expected: raise ValueError('hash')
    with sqlite3.connect(pending.as_uri()+'?mode=ro',uri=True) as conn:
        if conn.execute('PRAGMA journal_mode').fetchone()[0]!='delete' or conn.execute('PRAGMA quick_check(1)').fetchone()[0]!='ok': raise ValueError('check')
    if hashlib.sha256(pending.read_bytes()).hexdigest()!=expected: raise ValueError('changed')
    os.link(pending,out);pending.unlink();return out

class Fixtures(unittest.TestCase):
    def test_query_bounds(self):
        self.assertEqual(query(struct.pack('<QqqqqQQ',11,10,100,20,1000,4096,512)),(11,20,100))
        for lowest in [-1,101]:
            with self.assertRaises(ValueError):query(struct.pack('<QqqqqQQ',11,10,100,lowest,1000,4096,512))
    def test_record_offsets_and_unicode(self):
        n,rows=page(struct.pack('<q',100)+record(20,'猫')+record(30,'next'),10)
        self.assertEqual((n,[r[-1] for r in rows]),(100,['猫','next']))
    def test_truncation_and_invalid_versions(self):
        data=struct.pack('<q',100)+record()
        for n in range(9,len(data)):
            with self.assertRaises(ValueError):page(data[:n],10)
        b=bytearray(data);b[12]=3
        with self.assertRaises(ValueError):page(b,10)
        b=bytearray(data);b[66]=62;b[64]=8
        with self.assertRaises(ValueError):page(b,10)
    def test_order_and_utf16(self):
        with self.assertRaises(ValueError):page(struct.pack('<q',100)+record(30)+record(20),10)
        b=bytearray(struct.pack('<q',100)+record());b[68:70]=b'\x00\xd8'
        with self.assertRaises(UnicodeError):page(b,10)
    def test_sqlite_fresh_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);source=root/'source.db';dest=root/'dest'
            with sqlite3.connect(source) as c:c.execute('CREATE TABLE data(v INTEGER)');c.execute('INSERT INTO data VALUES(19)')
            digest=hashlib.sha256(source.read_bytes()).hexdigest();out=recover(source,dest,digest)
            with sqlite3.connect(out) as c:self.assertEqual(c.execute('SELECT v FROM data').fetchone(),(19,))
            self.assertEqual(hashlib.sha256(out.read_bytes()).hexdigest(),digest)
            with self.assertRaises(FileExistsError):recover(source,dest,digest)
    def test_sqlite_wrong_hash_no_publish(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);source=root/'source.db';dest=root/'dest'
            with sqlite3.connect(source) as c:c.execute('CREATE TABLE data(v INTEGER)')
            with self.assertRaises(ValueError):recover(source,dest,'0'*64)
            self.assertFalse((dest/'restored.sqlite3').exists())
if __name__=='__main__':unittest.main(verbosity=2)
