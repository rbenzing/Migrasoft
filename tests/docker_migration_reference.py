"""Independent format and streaming checks; no Docker daemon or Rust execution."""
import hashlib, io, pathlib, re, tarfile, tempfile, unittest

def valid_id(s): return re.fullmatch(r'sha256:[a-f0-9]{64}',s) is not None

def tar_header(b):
    if len(b)!=512 or b[0]==0 or b[257:262]!=b'ustar': return False
    try: expected=int(b[148:156].strip(b' \0'),8)
    except ValueError: return False
    return expected==sum(b[:148])+256+sum(b[156:])

def bounded_copy(src,dst,limit):
    h=hashlib.sha256();size=0
    while block:=src.read(65536):
        size+=len(block)
        if size>limit: raise ValueError('limit')
        dst.write(block);h.update(block)
    return size,h.hexdigest()

class DockerReference(unittest.TestCase):
    def test_id(self):
        self.assertTrue(valid_id('sha256:'+'a'*64))
        for bad in ['--help','latest','sha256:'+'A'*64,'sha256:'+'a'*63,'sha256:'+'a'*64+'\n']:self.assertFalse(valid_id(bad))
    def test_tar_header(self):
        out=io.BytesIO()
        with tarfile.open(fileobj=out,mode='w',format=tarfile.USTAR_FORMAT) as t:
            info=tarfile.TarInfo('manifest.json');data=b'[]';info.size=len(data);t.addfile(info,io.BytesIO(data))
        b=out.getvalue();self.assertTrue(tar_header(b[:512]));self.assertFalse(tar_header(b'b'+b[1:512]));self.assertFalse(tar_header(b[:511]))
    def test_bounded_copy(self):
        data=b'x'*100000;out=io.BytesIO();self.assertEqual(bounded_copy(io.BytesIO(data),out,len(data)),(len(data),hashlib.sha256(data).hexdigest()));self.assertEqual(out.getvalue(),data)
        out=io.BytesIO()
        with self.assertRaises(ValueError):bounded_copy(io.BytesIO(data),out,70000)
        self.assertLessEqual(len(out.getvalue()),70000)
    def test_non_overwrite(self):
        with tempfile.TemporaryDirectory() as t:
            d=pathlib.Path(t);(d/'pending').write_bytes(b'new');(d/'image.tar').write_bytes(b'old')
            import os
            with self.assertRaises(FileExistsError):os.link(d/'pending',d/'image.tar')
            self.assertEqual((d/'image.tar').read_bytes(),b'old')
if __name__=='__main__':unittest.main(verbosity=2)
