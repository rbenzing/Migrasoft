"""Independent personal-folder planning contract, not execution of the Rust code."""
import hashlib, hmac, json, ntpath, unittest

NAMES={'Desktop','Documents','Downloads','Music','Pictures','Videos','Favorites','Saved Games'}
def plan(selected, available, repo, key=b'fixture-key'):
    if not selected or len(set(selected))!=len(selected) or not set(selected)<=NAMES: raise ValueError('invalid selection')
    def parts(p):
        drive,tail=ntpath.splitdrive(ntpath.normpath(p));return (drive.casefold(),*tail.casefold().strip('\\').split('\\'))
    def overlap(a,b):
        a,b=parts(a),parts(b);return a[:len(b)]==b or b[:len(a)]==a
    rows=[]
    for name in sorted(selected):
        path=available.get(name)
        if not path or overlap(repo,path) or any(overlap(path,row['path']) for row in rows):raise ValueError('unavailable or overlapping')
        rows.append({'id':name,'path':path})
    # Independent HMAC stand-in for the Rust keyed BLAKE3 approval, not a wire vector.
    return rows,hmac.new(key,json.dumps(['personal-v1',repo,rows],separators=(',',':')).encode(),hashlib.sha256).hexdigest()

class Tests(unittest.TestCase):
    def setUp(self):self.available={'Desktop':r'C:\Users\A\Desktop','Documents':r'D:\Docs'};self.repo=r'E:\backup'
    def test_order_independent(self):self.assertEqual(plan(['Desktop','Documents'],self.available,self.repo),plan(['Documents','Desktop'],self.available,self.repo))
    def test_invalid_selections(self):
        for ids in ([],['Desktop','Desktop'],['AppData'],['Music']):
            with self.assertRaises(ValueError):plan(ids,self.available,self.repo)
    def test_overlap(self):
        for p in (r'c:\users\a\desktop',r'C:\Users\A\Desktop\nested',r'C:\Users\A'):
            with self.assertRaises(ValueError):plan(['Desktop','Documents'],dict(self.available,Documents=p),self.repo)
        with self.assertRaises(ValueError):plan(['Desktop'],self.available,r'C:\Users\A\Desktop\backup')
    def test_stale_approval(self):
        first=plan(['Documents'],self.available,self.repo)[1]
        self.assertNotEqual(first,plan(['Documents'],dict(self.available,Documents=r'D:\Other'),self.repo)[1]);self.assertNotEqual(first,plan(['Documents'],self.available,r'E:\other')[1])
    def test_same_filename_distinct_namespaces(self):
        rows,_=plan(['Desktop','Documents'],self.available,self.repo);entries=[(row['id'],'report.txt') for row in rows];self.assertEqual(len(set(entries)),2)
if __name__=='__main__':unittest.main(verbosity=2)
