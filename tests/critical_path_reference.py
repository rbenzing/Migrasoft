"""Independent MPA2/repair/SID/batch contracts. Not Rust or native Windows execution."""
import hashlib, hmac, io, os, pathlib, ssl, struct, socket, tempfile, threading, unittest
from peer_reference import cert, exact, NAME
from permissions_reference import fixture, parse, sid, ace
from reference_vectors import seal, open_object, ROOTKEY, REPO
from cryptography.exceptions import InvalidTag
BLOCK=131072
TOKEN=bytes(range(32))
DATA=b'MA02'+bytes(range(256))*1024

def receiver(stream, target, token, data_limit):
    if exact(stream,4)!=b'MPA2' or not hmac.compare_digest(exact(stream,32),token):raise ValueError('authentication')
    length=struct.unpack('>Q',exact(stream,8))[0];digest=exact(stream,32)
    if length<4 or length>data_limit or target.exists():raise ValueError('bounds')
    stage=target.with_name('.partial-'+digest.hex())
    with stage.open('r+b' if stage.exists() else 'x+b') as f:
        prefix=f.read();offset=len(prefix)
        if offset>length:raise ValueError('offset')
        stream.sendall(b'GO02'+struct.pack('>Q',offset)+hashlib.sha256(prefix).digest())
        if exact(stream,4)!=b'ACK2':raise ValueError('prefix not approved')
        while offset<length:
            block=exact(stream,min(BLOCK,length-offset))
            if offset==0 and block[:4] not in (b'MA01',b'MA02'):raise ValueError('magic')
            f.write(block);offset+=len(block)
        if exact(stream,4)!=b'END2':raise ValueError('completion')
        f.flush();os.fsync(f.fileno());f.seek(0);contents=f.read()
        if hashlib.sha256(contents).digest()!=digest:raise ValueError('digest')
    os.link(stage,target);stage.unlink();stream.sendall(b'DONE')

def exchange(root,target,token,mode='complete'):
    cp,kp=cert(root,'resume');srv=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);srv.minimum_version=srv.maximum_version=ssl.TLSVersion.TLSv1_3;srv.load_cert_chain(cp,kp)
    cli=ssl.create_default_context(cafile=str(cp));cli.minimum_version=cli.maximum_version=ssl.TLSVersion.TLSv1_3
    a,b=socket.socketpair();a.settimeout(5);b.settimeout(5);errors=[];observed=[]
    def serve():
        try:
            with a,srv.wrap_socket(a,server_side=True) as s:receiver(s,target,token,len(DATA))
        except (OSError,ValueError) as e:errors.append(e)
    th=threading.Thread(target=serve);th.start()
    try:
        with b,cli.wrap_socket(b,server_hostname=NAME) as s:
            s.sendall(b'MPA2'+token+struct.pack('>Q',len(DATA))+hashlib.sha256(DATA).digest())
            if exact(s,4)!=b'GO02':raise ValueError('offer')
            offset=struct.unpack('>Q',exact(s,8))[0];observed.append(offset);prefix=exact(s,32)
            if prefix==hashlib.sha256(DATA[:offset]).digest():
                s.sendall(b'ACK2')
                if mode=='interrupt':s.sendall(DATA[offset:offset+BLOCK])
                else:
                    s.sendall(DATA[offset:]+b'END2');observed.append(exact(s,4))
            else:s.sendall(b'NOPE')
    except (OSError,ValueError) as e:errors.append(e)
    finally:th.join(7)
    if th.is_alive():raise RuntimeError('TLS reference receiver did not terminate')
    return observed,errors

def dependency_order(graph):
    pending=set(range(len(graph)));out=[]
    for i,deps in enumerate(graph):
        if i in deps or len(set(deps))!=len(deps) or any(not 0<=d<len(graph) for d in deps):raise ValueError('invalid graph')
    while pending:
        ready=sorted(i for i in pending if not pending.intersection(graph[i]))
        if not ready:raise ValueError('cycle')
        pending.remove(ready[0]);out.append(ready[0])
    return out

class CriticalReference(unittest.TestCase):
    def test_tls_fresh_invitation_resume(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);target=root/'out.migra'
            first,err=exchange(root,target,TOKEN,'interrupt');self.assertEqual(first,[0]);self.assertTrue(err);self.assertFalse(target.exists())
            stage=next(root.glob('.partial-*'));self.assertEqual(stage.read_bytes(),DATA[:BLOCK])
            second,err=exchange(root,target,bytes(reversed(TOKEN)));self.assertEqual(second,[BLOCK,b'DONE']);self.assertFalse(err);self.assertEqual(target.read_bytes(),DATA);self.assertFalse(stage.exists())
    def test_modified_partial_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);target=root/'out.migra';exchange(root,target,TOKEN,'interrupt');stage=next(root.glob('.partial-*'));b=bytearray(stage.read_bytes());b[20]^=1;stage.write_bytes(b)
            second,err=exchange(root,target,bytes(reversed(TOKEN)));self.assertEqual(second,[BLOCK]);self.assertTrue(err);self.assertFalse(target.exists());self.assertEqual(stage.read_bytes(),bytes(b))
    def test_repair_authenticates_donor_before_quarantine(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);target=root/'target';quarantine=root/'quarantine';target.write_bytes(b'corrupt');donor=seal(ROOTKEY,REPO,bytes([7])*32,b'fixture')
            broken=bytearray(donor);broken[-1]^=1
            with self.assertRaises(InvalidTag):open_object(ROOTKEY,REPO,bytes(broken))
            self.assertEqual(target.read_bytes(),b'corrupt');self.assertFalse(quarantine.exists())
            self.assertEqual(open_object(ROOTKEY,REPO,donor),b'fixture');quarantine.write_bytes(target.read_bytes());target.unlink();target.write_bytes(donor)
            self.assertEqual(quarantine.read_bytes(),b'corrupt');self.assertEqual(open_object(ROOTKEY,REPO,target.read_bytes()),b'fixture')
    def test_repair_rejects_foreign_repository_and_key(self):
        donor=seal(ROOTKEY,REPO,bytes([7])*32,b'fixture')
        with self.assertRaises(InvalidTag):open_object(bytes(32),REPO,donor)
        with self.assertRaises(ValueError):open_object(ROOTKEY,bytes(16),donor)
    def test_sid_reconstruction_preserves_ace_order_and_masks(self):
        old,group,entries=parse(fixture());new_owner=sid(21,7,8,9,1002);g=sid(32,545);body=ace(1,0,new_owner)+ace(0,16,g)
        acl=struct.pack('<BBHHH',2,0,len(body)+8,2,0)+body
        translated=struct.pack('<BBHIIII',1,0,0x8004,20,20+len(new_owner),0,20+len(new_owner)+len(g))+new_owner+g+acl
        o,new_group,rows=parse(translated);self.assertNotEqual(old,o);self.assertEqual(new_group,group);self.assertEqual([r[:3] for r in rows],[r[:3] for r in entries]);self.assertEqual(rows[0][3],o)
    def test_batch_order_and_rejection(self):
        self.assertEqual(dependency_order([[2],[0],[]]),[2,0,1])
        for g in ([[1],[0]],[[0]],[[],[0,0]],[[1]]):
            with self.assertRaises(ValueError):dependency_order(g)
    def test_batch_stops_at_reboot_or_uncertain_registration(self):
        def completed(rows):
            done=[]
            for i,(code,verified) in enumerate(rows):
                if code!=0 or not verified:break
                done.append(i)
            return done
        self.assertEqual(completed([(0,True),(3010,True),(0,True)]),[0]);self.assertEqual(completed([(0,False),(0,True)]),[]);self.assertEqual(completed([(0,True),(0,True)]),[0,1])
    def test_merge_no_replace_and_preserve_both(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);old=root/'document.txt';old.write_bytes(b'original');stage=root/'stage';stage.write_bytes(b'recovered')
            with self.assertRaises(FileExistsError):os.link(stage,old)
            alternate=root/'document.txt.migrasoft-aaaaaaaa-bbbbbbbb';os.link(stage,alternate);stage.unlink()
            self.assertEqual(old.read_bytes(),b'original');self.assertEqual(alternate.read_bytes(),b'recovered')
            self.assertEqual(hashlib.sha256(alternate.read_bytes()).digest(),hashlib.sha256(b'recovered').digest())
if __name__=='__main__':unittest.main(verbosity=2)
