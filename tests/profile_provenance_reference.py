"""Independent profile-provenance policy model, not Rust or Windows execution."""
import hashlib, hmac, json, re, unittest

NAMES={'Desktop','Documents','Downloads','Music','Pictures','Videos','Favorites','Saved Games'}
def validate(origin, entries):
    sid=origin['source_sid']; parts=sid.split('-')
    if parts[:4]!=['S','1','5','21'] or len(parts)!=8 or any(not re.fullmatch(r'0|[1-9][0-9]{0,9}',s) or int(s)>2**32-1 for s in parts[4:]) or int(parts[-1])<1000: raise ValueError('SID')
    p=origin['source_profile']
    if not re.match(r'^[A-Za-z]:\\[^\\]+',p) or any(x in ('','.','..') or ':' in x or '%' in x for x in p[3:].split('\\')): raise ValueError('path')
    names=origin['folders']
    if not names or names!=sorted(set(names)) or not set(names)<=NAMES: raise ValueError('selection')
    roots=[]
    for path,directory,acl in entries:
        if not path or path[0] not in names or acl: raise ValueError('entry')
        if len(path)==1:
            if not directory: raise ValueError('root')
            roots.append(path[0])
    if sorted(roots)!=names: raise ValueError('roots')

def approval(origin,destination_sid,root_identity,folder,manifest,items):
    if origin is None or folder not in origin['folders']: raise ValueError('provenance required')
    return hmac.new(b'fixture-key',json.dumps(['personal-merge-v2',origin,destination_sid,root_identity,folder,manifest,items],sort_keys=True).encode(),hashlib.sha256).hexdigest()

class Tests(unittest.TestCase):
    def setUp(self):
        self.origin={'source_sid':'S-1-5-21-1-2-3-1001','source_profile':r'C:\Users\Source','folders':['Desktop','Documents']}
        self.entries=[(['Desktop'],True,False),(['Documents'],True,False),(['Documents','a.txt'],False,False)]
    def test_exact_roots(self):
        validate(self.origin,self.entries)
        for entries in [self.entries[1:],self.entries+[(['Music'],True,False)],self.entries+[self.entries[0]], [(['Desktop'],False,False),*self.entries[1:]]]:
            with self.assertRaises(ValueError):validate(self.origin,entries)
    def test_invalid_identity(self):
        for sid in ['S-1-5-18','S-1-5-21-01-2-3-1001','S-1-5-21-1-2-3-999']:
            with self.assertRaises(ValueError):validate(dict(self.origin,source_sid=sid),self.entries)
        for path in [r'C:\Users\..\Windows',r'\\server\share',r'C:\Users\A:stream']:
            with self.assertRaises(ValueError):validate(dict(self.origin,source_profile=path),self.entries)
    def test_selection_and_acl(self):
        for names in [[],['Documents','Desktop'],['Desktop','Desktop'],['AppData']]:
            with self.assertRaises(ValueError):validate(dict(self.origin,folders=names),self.entries)
        with self.assertRaises(ValueError):validate(self.origin,self.entries+[(['Documents','secret'],False,True)])
    def test_legacy_and_generic_not_mergeable(self):
        for origin,folder in [(None,'Desktop'),(self.origin,'Downloads')]:
            with self.assertRaises(ValueError):approval(origin,'dest',(1,2),folder,'hash',[])
    def test_approval_binds_both_sids_and_root(self):
        args=[self.origin,'S-1-5-21-4-5-6-1002',(1,2),'Documents','digest',[['a.txt','create']]]
        token=approval(*args)
        for index,value in [(0,dict(self.origin,source_sid='S-1-5-21-1-2-3-1002')),(1,'S-1-5-21-4-5-6-1003'),(2,(1,3)),(3,'Desktop'),(4,'new-digest'),(5,[])]:
            changed=args[:];changed[index]=value;self.assertNotEqual(token,approval(*changed))
if __name__=='__main__':unittest.main(verbosity=2)
