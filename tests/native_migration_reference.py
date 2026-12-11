"""Independent policy fixtures only; not Windows native or Rust execution."""
import ctypes as c
import hashlib
import pathlib
import re
import tempfile
import unittest

class FileInfo(c.Structure):
    _fields_ = [('size',c.c_uint32),('path',c.c_void_p),('handle',c.c_void_p),('subject',c.c_void_p)]
class TrustData(c.Structure):
    _fields_ = [('size',c.c_uint32),('policy',c.c_void_p),('sip',c.c_void_p),('ui',c.c_uint32),('revocation',c.c_uint32),('choice',c.c_uint32),('file',c.c_void_p),('action',c.c_uint32),('state',c.c_void_p),('url',c.c_void_p),('flags',c.c_uint32),('context',c.c_uint32),('signature',c.c_void_p)]

def allowed(name):
    return re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.-]{0,63}',name) is not None and not name.endswith('.')

class NativeMigrationReference(unittest.TestCase):
    def test_x64_native_layout_reference(self):
        self.assertEqual(c.sizeof(FileInfo),32)
        self.assertEqual(c.sizeof(TrustData),88)
        self.assertEqual(TrustData.state.offset,56)
        self.assertEqual(TrustData.signature.offset,80)
    def test_exact_zero_only_policy(self):
        for code in [1, 0x800b0100, 0x800b0109, 0x80092013, 0xffffffff]:
            self.assertFalse(code == 0)
        self.assertTrue(0 == 0)
    def test_restricted_distro_name(self):
        for n in ['Ubuntu','Ubuntu-24.04','a','x'*64]: self.assertTrue(allowed(n))
        for n in ['--import','-a','x y','x\n','x.','../x','x/y','x\\y','x"y','é','x'*65,'']: self.assertFalse(allowed(n))
    def test_new_directory_refuses_existing_data(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'existing';p.mkdir();(p/'sentinel').write_bytes(b'keep')
            with self.assertRaises(FileExistsError): p.mkdir()
            self.assertEqual((p/'sentinel').read_bytes(),b'keep')
    def test_hash_detects_changed_tar(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'fixture.tar';p.write_bytes(b'fixture, not a real TAR')
            h=hashlib.sha256(p.read_bytes()).hexdigest();p.write_bytes(b'changed')
            self.assertNotEqual(h,hashlib.sha256(p.read_bytes()).hexdigest())

if __name__=='__main__': unittest.main(verbosity=2)
