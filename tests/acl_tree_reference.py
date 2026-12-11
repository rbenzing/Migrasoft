"""Independent restricted tree policy model; not Windows ACL execution."""
from dataclasses import replace
import unittest
from acl_restore_reference import A, B, G, SY, BA, Ace, Descriptor, plan

def directory():
    return Descriptor(entries=(Ace(A,flags=3),Ace(SY,flags=3)))

def validate(entries):
    if not 1<=len(entries)<=1024 or sum(len(p)==1 for p,_,_,_ in entries)!=1 or not entries[0][1]:
        raise ValueError('single rooted tree required')
    owner,group=entries[0][2].owner,entries[0][2].group
    seen=set(); dirs=set(); result=[]
    for p,is_dir,d,streams in entries:
        if not p or any(not x or x in ('.','..') for x in p) or tuple(x.upper() for x in p) in seen or (len(p)>1 and p[:-1] not in dirs):
            raise ValueError('invalid tree')
        if streams or (d.owner,d.group)!=(owner,group):raise ValueError('unsupported entry')
        seen.add(tuple(x.upper() for x in p))
        if is_dir:
            dirs.add(p)
        result.append(plan(d,directory=is_dir))
    return result

class TreeTests(unittest.TestCase):
    def setUp(self):self.root=(('Tree',),True,directory(),False);self.file=(('Tree','file'),False,Descriptor(),False)
    def test_private_tree(self):self.assertEqual(validate([self.root,self.file]),[(G,(B,SY)),(G,(B,SY))])
    def test_nested_and_admin_file(self):
        nested=(('Tree','nested'),True,directory(),False);file=(('Tree','nested','file'),False,Descriptor(entries=(Ace(A),Ace(BA))),False)
        self.assertEqual(validate([self.root,nested,file])[-1],(G,(B,BA)))
    def test_missing_parent_duplicate_and_multiple_roots(self):
        for entries in ([self.root,(('Tree','missing','f'),False,Descriptor(),False)],[self.root,self.file,(('Tree','FILE'),False,Descriptor(),False)],[self.root,(('Other',),True,directory(),False)]):
            with self.assertRaises(ValueError):validate(entries)
    def test_mixed_identity_and_streams(self):
        for file in [(self.file[0],False,replace(Descriptor(),group='S-1-5-21-7-8-9-513'),False),(self.file[0],False,Descriptor(),True)]:
            with self.assertRaises(ValueError):validate([self.root,file])
    def test_directory_order_flags_and_protection(self):
        for d in (Descriptor(),replace(directory(),protected=False),replace(directory(),entries=(Ace(A,flags=0),Ace(BA,flags=3)))):
            with self.assertRaises(ValueError):validate([(self.root[0],True,d,False),self.file])
    def test_explicit_directory_variants(self):
        from acl_restore_reference import plan_entries
        d=replace(directory(),entries=(Ace(BA,flags=0,mask=0x1301bf),Ace(A,flags=3),Ace(SY,flags=3,mask=0x120089)))
        self.assertEqual(validate([(self.root[0],True,d,False),self.file])[0],(G,(BA,B,SY)))
        self.assertEqual(plan_entries(d,directory=True)[1],(Ace(BA,mask=0x1301bf),Ace(B,flags=3),Ace(SY,flags=3,mask=0x120089)))
    def test_inherited_file_and_limit(self):
        with self.assertRaises(ValueError):validate([self.root,(self.file[0],False,replace(Descriptor(),entries=(Ace(A,flags=16),Ace(SY))),False)])
        with self.assertRaises(ValueError):validate([self.root]+[(('Tree',str(i)),False,Descriptor(),False) for i in range(1024)])
if __name__=='__main__':unittest.main(verbosity=2)
