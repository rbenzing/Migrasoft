"""Independent protected-file policy and create-new semantics, not native DACL tests."""
import pathlib, tempfile, unittest
from dataclasses import dataclass, replace
A='S-1-5-21-1-2-3-1001'; B='S-1-5-21-4-5-6-1002'; G='S-1-5-21-4-5-6-513'; SY='S-1-5-18'; BA='S-1-5-32-544'
@dataclass(frozen=True)
class Ace:
    trustee:str; kind:str='allow'; flags:int=0; mask:int=0x1f01ff
@dataclass(frozen=True)
class Descriptor:
    owner:str=A; group:str='S-1-5-21-1-2-3-513'; protected:bool=True; entries:tuple=(Ace(A),Ace(SY))
def plan_entries(d,user=B,group=G,directory=False):
    if not d.protected or not 1<=len(d.entries)<=3:raise ValueError('unsupported DACL')
    source_primary=d.owner.rsplit('-',1)[0]+'-513';target_primary=user.rsplit('-',1)[0]+'-513'
    if not (d.group==group or (d.group==d.owner and group==user) or (d.group==source_primary and group==target_primary)):raise ValueError('group mismatch')
    trustees=[]; entries=[]
    for a in d.entries:
        if a.kind!='allow' or a.flags not in ((0,3) if directory else (0,)) or a.mask not in (0x1f01ff,0x120089,0x1200a9,0x1301bf):raise ValueError('unsupported ACE')
        sid=user if a.trustee==d.owner else a.trustee
        if a.trustee!=d.owner and a.trustee not in (SY,BA):raise ValueError('unknown trustee')
        if sid in trustees:raise ValueError('duplicate trustee')
        if sid==user and (a.mask!=0x1f01ff or a.flags!=(3 if directory else 0)):raise ValueError("owner full control required")
        trustees.append(sid);entries.append(replace(a,trustee=sid))
    if user not in trustees:raise ValueError('missing user')
    return group,tuple(entries)
def plan(d,user=B,group=G,directory=False):
    group,entries=plan_entries(d,user,group,directory)
    return group,tuple(a.trustee for a in entries)
class Tests(unittest.TestCase):
    def test_preserves_order_and_maps_owner_group(self):self.assertEqual(plan(Descriptor(entries=(Ace(SY),Ace(A),Ace(BA)))),(G,(SY,B,BA)))
    def test_rejects_inheritance_and_deny(self):
        for a in (Ace(A,flags=16),Ace(A,flags=3),Ace(A,kind='deny'),Ace(A,mask=0x120089)):
            with self.assertRaises(ValueError):plan(Descriptor(entries=(a,Ace(SY))))
    def test_refuses_unknown_trustee_and_duplicate(self):
        for entries in ((Ace(A),Ace('S-1-1-0')),(Ace(A),Ace(A)),(Ace(SY),)):
            with self.assertRaises(ValueError):plan(Descriptor(entries=entries))
    def test_group_bound_to_primary_group(self):
        with self.assertRaises(ValueError):plan(replace(Descriptor(),group='S-1-5-21-7-8-9-513'))
    def test_unprotected_rejected(self):
        with self.assertRaises(ValueError):plan(replace(Descriptor(),protected=False))
    def test_limited_rights_exact_and_ordered(self):
        source=Descriptor(entries=(Ace(BA,mask=0x1200a9),Ace(A),Ace(SY,mask=0x120089)))
        self.assertEqual(plan_entries(source),(G,(Ace(BA,mask=0x1200a9),Ace(B),Ace(SY,mask=0x120089))))
    def test_reject_generic_reserved_and_zero_rights(self):
        for mask in (0,0x80000000,0x01000000,0xffffffff):
            with self.assertRaises(ValueError):plan_entries(Descriptor(entries=(Ace(A),Ace(SY,mask=mask))))
    def test_create_new_preserves_existing(self):
        with tempfile.TemporaryDirectory() as td:
            p=pathlib.Path(td)/'new';p.mkdir();f=p/'file';f.write_bytes(b'original')
            with self.assertRaises(FileExistsError):p.mkdir()
            with self.assertRaises(FileExistsError):
                with f.open('xb') as out:out.write(b'replacement')
            self.assertEqual(f.read_bytes(),b'original')
if __name__=='__main__':unittest.main(verbosity=2)
