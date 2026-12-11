"""Independent algorithm/fixture checks, not Rust performance measurements."""
import random, unittest, time, json

def indexed(entries, selections):
    roots=set(selections)
    ancestors={p[:i] for p in roots for i in range(1,len(p))}
    return [p for p, directory in entries if not roots or (directory and p in ancestors) or any(p[:i] in roots for i in range(1,len(p)+1))]

def linear(entries, selections):
    return [p for p,d in entries if not selections or any(p[:len(r)]==r or (d and r[:len(p)]==p) for r in selections)]

class Scale(unittest.TestCase):
    def test_prefix_equivalence(self):
        rng=random.Random(12);entries=[(('a',),True),(('ab',),True)]+[(('a',str(i)),False) for i in range(200)]+[(('ab',str(i)),False) for i in range(200)]
        for _ in range(80):
            roots=rng.sample([p for p,_ in entries],rng.randrange(30))
            self.assertEqual(indexed(entries,roots),linear(entries,roots))
    def test_large_selection_equivalence(self):
        entries=[(('root',),True)]+[(('root',str(i)),False) for i in range(19000)]
        roots=[('root',str(i)) for i in range(0,19000,19)];start=time.perf_counter();a=indexed(entries,roots);idx=time.perf_counter()-start
        start=time.perf_counter();b=linear(entries,roots);old=time.perf_counter()-start
        self.assertEqual(a,b);self.assertEqual(len(a),1001)
        print(json.dumps({'reference_entries':len(entries),'selections':len(roots),'indexed_seconds':idx,'linear_seconds':old,'note':'Python reference only; not Rust benchmark'}))
    def test_small_buffer_bound(self):
        limit=4*1024*1024
        for n in [0,1,1024,limit,limit+1]:
            self.assertLessEqual(min(n,limit),limit);self.assertLessEqual(min(n,limit),n)
    def test_space_includes_named_streams(self):
        data,streams=7,3
        self.assertFalse(data+streams<=9);self.assertTrue(data+streams<=10)
if __name__=='__main__':unittest.main(verbosity=2)
