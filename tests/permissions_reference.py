"""Independent binary ACL/mapping contract checks; not native Windows or Rust execution."""
import struct, unittest

def sid(*sub): return bytes([1,len(sub)])+bytes.fromhex('000000000005')+struct.pack('<'+'I'*len(sub),*sub)
def ace(t,flags,who): return struct.pack('<BBHI',t,flags,8+len(who),0x120089)+who
def fixture():
    owner,group=sid(21,1,2,3,1001),sid(32,545)
    body=ace(1,0,owner)+ace(0,16,group)
    acl=struct.pack('<BBHHH',2,0,len(body)+8,2,0)+body
    return struct.pack('<BBHIIII',1,0,0x8004,20,20+len(owner),0,20+len(owner)+len(group))+owner+group+acl

def parse(blob):
    if not 20<=len(blob)<=65536: raise ValueError('length')
    revision,reserved,control,o,g,s,a=struct.unpack_from('<BBHIIII',blob)
    if (revision,reserved)!=(1,0) or control&0x8004!=0x8004 or control&~0x950f or s: raise ValueError('control')
    if any(p<20 or p%4 or p>=len(blob) for p in (o,g,a)): raise ValueError('offset')
    def read_sid(offset,end):
        h=blob[offset:offset+8]
        if len(h)!=8 or h[0]!=1 or h[1]>15 or offset+8+h[1]*4>end: raise ValueError('sid')
        n=8+h[1]*4
        return 'S-1-'+str(int.from_bytes(h[2:8],'big'))+''.join('-'+str(v[0]) for v in struct.iter_unpack('<I',blob[offset+8:offset+n])),n
    owner,on=read_sid(o,len(blob));group,gn=read_sid(g,len(blob))
    if a+8>len(blob): raise ValueError('acl header')
    rev,res,n,count,res2=struct.unpack_from('<BBHHH',blob,a)
    if rev not in (2,4) or res or res2 or n<8 or n%4 or a+n>len(blob) or count>1024: raise ValueError('acl')
    overlap=lambda x,xn,y,yn: x<y+yn and y<x+xn
    if overlap(o,on,a,n) or overlap(g,gn,a,n) or (overlap(o,on,g,gn) and (o,on)!=(g,gn)): raise ValueError('overlap')
    pos=a+8; entries=[]
    for _ in range(count):
        if pos+8>a+n: raise ValueError('ace header')
        typ,flags,size,mask=struct.unpack_from('<BBHI',blob,pos)
        if typ not in (0,1) or flags&~31 or size<16 or size%4 or pos+size>a+n: raise ValueError('ace')
        trustee,length=read_sid(pos+8,pos+size)
        if length+8!=size: raise ValueError('ace sid length')
        entries.append((typ,flags,mask,trustee));pos+=size
    return owner,group,entries

class PermissionContract(unittest.TestCase):
    def test_preserves_order_masks_and_flags(self):
        o,g,entries=parse(fixture());self.assertEqual(o,'S-1-5-21-1-2-3-1001');self.assertEqual(g,'S-1-5-32-545');self.assertEqual(entries,[(1,0,0x120089,o),(0,16,0x120089,g)])
    def test_truncation(self):
        b=fixture()
        for i in range(len(b)):
            with self.assertRaises(ValueError):parse(b[:i])
    def test_absent_null_dacl_sacl(self):
        for at,val in [(2,0x8000),(12,20),(16,0)]:
            b=bytearray(fixture());struct.pack_into('<H' if at==2 else '<I',b,at,val)
            with self.assertRaises(ValueError):parse(b)
    def test_overlapping_offsets(self):
        b=bytearray(fixture());struct.pack_into('<I',b,16,20)
        with self.assertRaises(ValueError):parse(b)
    def test_unsupported_ace_and_flags(self):
        for off,v in [(8,5),(9,0x40)]:
            b=bytearray(fixture());a=struct.unpack_from('<I',b,16)[0];b[a+off]=v
            with self.assertRaises(ValueError):parse(b)
    def test_ace_size_and_count_bounds(self):
        for off,v in [(4,1025),(10,4),(10,65532)]:
            b=bytearray(fixture());a=struct.unpack_from('<I',b,16)[0];struct.pack_into('<H',b,a+off,v)
            with self.assertRaises(ValueError):parse(b)
    def test_empty_dacl_is_distinct_from_null(self):
        b=bytearray(fixture());a=struct.unpack_from('<I',b,16)[0];struct.pack_into('<HH',b,a+2,8,0);self.assertEqual(parse(b[:a+8])[2],[])
if __name__=='__main__': unittest.main()
