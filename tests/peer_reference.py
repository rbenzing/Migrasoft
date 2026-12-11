"""Independent Python/OpenSSL MPA1 contract tests. Not Rust execution or interoperability."""
import datetime, hashlib, hmac, os, pathlib, socket, ssl, struct, tempfile, threading, unittest
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID
NAME='migrasoft-peer.local'; TOKEN=bytes(range(32)); DATA=b'MA01'+bytes(range(256))*1024

def exact(s,n):
    out=bytearray()
    while len(out)<n:
        b=s.recv(n-len(out))
        if not b: raise ValueError('truncated')
        out.extend(b)
    return bytes(out)
def offer(data,token=TOKEN,length=None,digest=None):
    return b'MPA1'+token+struct.pack('>Q',len(data) if length is None else length)+(digest if digest is not None else hashlib.sha256(data).digest())
def receive(s,target,max_bytes):
    if exact(s,4)!=b'MPA1' or not hmac.compare_digest(exact(s,32),TOKEN):raise ValueError('auth')
    n=struct.unpack('>Q',exact(s,8))[0];digest=exact(s,32)
    if n<4 or n>max_bytes or target.exists():raise ValueError('size or destination')
    stage=target.with_suffix('.partial')
    try:
        with stage.open('xb') as f:
            s.sendall(b'GO01');left=n;h=hashlib.sha256()
            while left:
                b=exact(s,min(left,131072))
                if left==n and b[:4]!=b'MA01':raise ValueError('magic')
                h.update(b);f.write(b);left-=len(b)
            if exact(s,4)!=b'END1' or h.digest()!=digest:raise ValueError('digest')
            f.flush();os.fsync(f.fileno())
        os.link(stage,target);s.sendall(b'DONE')
    finally:stage.unlink(missing_ok=True)

def cert(root,prefix):
    key=ec.generate_private_key(ec.SECP256R1());name=x509.Name([x509.NameAttribute(NameOID.COMMON_NAME,NAME)])
    now=datetime.datetime.now(datetime.timezone.utc)
    c=x509.CertificateBuilder().subject_name(name).issuer_name(name).public_key(key.public_key()).serial_number(x509.random_serial_number()).not_valid_before(now-datetime.timedelta(minutes=2)).not_valid_after(now+datetime.timedelta(hours=1)).add_extension(x509.SubjectAlternativeName([x509.DNSName(NAME)]),False).sign(key,hashes.SHA256())
    cpath=root/(prefix+'.pem');kpath=root/(prefix+'.key');cpath.write_bytes(c.public_bytes(serialization.Encoding.PEM));kpath.write_bytes(key.private_bytes(serialization.Encoding.PEM,serialization.PrivateFormat.PKCS8,serialization.NoEncryption()));return cpath,kpath

class PeerTests(unittest.TestCase):
    def exchange(self,variant='success'):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);target=root/'received.migra';cp,kp=cert(root,'receiver');other,_=cert(root,'other')
            server=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);server.minimum_version=server.maximum_version=ssl.TLSVersion.TLSv1_3;server.load_cert_chain(cp,kp)
            client=ssl.create_default_context(cafile=str(other if variant=='wrong_cert' else cp));client.minimum_version=client.maximum_version=ssl.TLSVersion.TLSv1_3
            errors=[];listener=socket.socket();listener.bind(('127.0.0.1',0));listener.listen(1);listener.settimeout(3);addr=listener.getsockname()
            if variant=='existing':target.write_bytes(b'keep me')
            def run():
                try:
                    with listener:
                        raw,_=listener.accept();raw.settimeout(3)
                        with raw,server.wrap_socket(raw,server_side=True) as s:receive(s,target,2**20)
                except (OSError,ValueError) as e:errors.append(e)
            th=threading.Thread(target=run);th.start()
            result=None;client_error=None
            try:
                with socket.create_connection(addr,timeout=3) as raw,client.wrap_socket(raw,server_hostname=NAME) as s:
                    self.assertEqual(s.version(),'TLSv1.3')
                    payload=DATA if variant!='wrong_magic' else b'BAD!'+DATA[4:]
                    s.sendall(offer(payload,token=bytes(32) if variant=='wrong_token' else TOKEN,length=2**21 if variant=='oversize' else None,digest=bytes(32) if variant=='bad_digest' else None))
                    if exact(s,4)==b'GO01':
                        s.sendall(payload[:10] if variant=='disconnect' else payload+b'END1')
                        if variant!='disconnect':result=exact(s,4)
            except (OSError,ValueError) as e:client_error=e
            finally:th.join(5)
            self.assertFalse(th.is_alive(),'server failed to terminate')
            self.assertFalse(target.with_suffix('.partial').exists())
            if variant=='success':self.assertEqual(result,b'DONE');self.assertEqual(target.read_bytes(),DATA);self.assertFalse(errors);self.assertIsNone(client_error)
            elif variant=='existing':self.assertEqual(target.read_bytes(),b'keep me');self.assertTrue(errors)
            else:self.assertFalse(target.exists());self.assertTrue(errors)
    def test_tls13_transfer(self):self.exchange()
    def test_wrong_certificate(self):self.exchange('wrong_cert')
    def test_wrong_token(self):self.exchange('wrong_token')
    def test_oversize(self):self.exchange('oversize')
    def test_bad_digest(self):self.exchange('bad_digest')
    def test_disconnect(self):self.exchange('disconnect')
    def test_existing_destination(self):self.exchange('existing')
    def test_wrong_magic(self):self.exchange('wrong_magic')
if __name__=='__main__':unittest.main(verbosity=2)
