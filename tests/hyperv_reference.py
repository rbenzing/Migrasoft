"""Independent Hyper-V tree policy/digest checks; no Hyper-V vendor execution."""
import hashlib,json,tempfile,unittest,pathlib,re
ID='12345678-abcd-1234-abcd-123456789abc'
def review(root):
    entries={}; seen=set(); configs=[]; disks=0
    for p in root.rglob('*'):
        rel=p.relative_to(root).as_posix(); parts=rel.split('/')
        if p.is_symlink() or rel.upper() in seen or len(parts)>16: raise ValueError('unsafe')
        seen.add(rel.upper())
        if p.is_dir(): entries[rel]={'directory':True,'size':0,'sha256':''}; continue
        if len(parts)!=3: raise ValueError('layout')
        suffix=p.suffix.lower()
        if suffix=='.vmcx' and parts[1].lower()=='virtual machines' and re.fullmatch('[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}',p.stem.lower()): configs.append(rel)
        elif suffix=='.vhdx' and parts[1].lower()=='virtual hard disks': disks+=1
        elif suffix in ('.vmrs','.vmgs') and parts[1].lower()=='virtual machines': pass
        else: raise ValueError('unsupported')
        data=p.read_bytes(); entries[rel]={'directory':False,'size':len(data),'sha256':hashlib.sha256(data).hexdigest()}
    if len(configs)!=1 or not disks or any(k.split('/')[0]!=configs[0].split('/')[0] for k in entries): raise ValueError('missing or extra VM')
    ordered={k:entries[k] for k in sorted(entries)}
    return hashlib.sha256(b'Migrasoft Hyper-V tree v1\0'+json.dumps(ordered,ensure_ascii=False,separators=(',',':')).encode()).hexdigest()
class HyperVReference(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(); self.root=pathlib.Path(self.tmp.name); self.disk=self.root/'Demo/Virtual Hard Disks/disk.vhdx'; self.config=self.root/f'Demo/Virtual Machines/{ID}.vmcx'
        for p,data in [(self.disk,b'disk'),(self.config,b'config')]: p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
    def tearDown(self):self.tmp.cleanup()
    def test_deterministic(self): self.assertEqual(review(self.root),"acd769dcf4d71d0bcf2068b37ea2941510542aa946a5fb707f98ad5fbf450663")
    def test_content_and_name_bound(self):
        a=review(self.root);self.disk.write_bytes(b'changed');b=review(self.root);self.assertNotEqual(a,b);self.disk.rename(self.disk.with_name('renamed.vhdx'));self.assertNotEqual(b,review(self.root))
    def test_checkpoint_rejected(self):
        self.disk.with_name('diff.avhdx').write_bytes(b'checkpoint');self.assertRaises(ValueError,review,self.root)
    def test_extra_root_rejected(self):
        (self.root/'Other').mkdir();self.assertRaises(ValueError,review,self.root)
    def test_no_disk_rejected(self):self.disk.unlink();self.assertRaises(ValueError,review,self.root)
    def test_symlink_rejected(self):
        self.disk.with_name('link.vhdx').symlink_to(self.disk);self.assertRaises(ValueError,review,self.root)
if __name__=='__main__':unittest.main()
