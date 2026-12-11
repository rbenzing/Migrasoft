"""Independent reference for reconstruction ordering and SHA-256 checks; not Rust or MSI tests."""
import hashlib, unittest

def order(states, deps):
    if any(i not in states or i in ds or len(set(ds)) != len(ds) or any(d not in states for d in ds) for i,ds in deps.items()):
        raise ValueError('invalid declaration')
    pending=set(deps); topo=[]
    while pending:
        ready=sorted(i for i in pending if not (set(deps[i]) & pending))
        if not ready: raise ValueError('cycle')
        i=ready[0];pending.remove(i);topo.append(i)
    states=states.copy();result=[]
    for i in topo:
        if states[i]=='candidate':
            if all(states[d] in ('candidate','present') for d in deps[i]): result.append(i)
            else: states[i]='blocked'
    return result

class Tests(unittest.TestCase):
    def test_order(self): self.assertEqual(order({0:'candidate',1:'candidate',2:'present'},{0:[1],1:[2]}),[1,0])
    def test_transitive_block(self): self.assertEqual(order({0:'candidate',1:'candidate',2:'missing'},{0:[1],1:[2]}),[])
    def test_cycle(self):
        with self.assertRaises(ValueError): order({0:'candidate',1:'candidate'},{0:[1],1:[0]})
    def test_duplicate_or_invalid_dep(self):
        for ds in ([1,1],[0],[2]):
            with self.assertRaises(ValueError): order({0:'candidate',1:'present'},{0:ds})
    def test_conflict_block(self): self.assertEqual(order({0:'candidate',1:'conflict'},{0:[1],1:[]}),[])
    def test_streaming_sha(self):
        data=b'installer fixture'*1234;expected=hashlib.sha256(data).hexdigest();h=hashlib.sha256()
        for start in range(0,len(data),117):h.update(data[start:start+117])
        self.assertEqual(h.hexdigest(),expected);self.assertNotEqual(hashlib.sha256(data+b'!').hexdigest(),expected)
if __name__=='__main__': unittest.main(verbosity=2)
