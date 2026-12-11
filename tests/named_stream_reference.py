"""Independent contract checks; not native Rust or Windows execution."""
import re, unittest

def validate(streams, directory=False):
    if len(streams)>16 or (directory and streams): raise ValueError('count or directory')
    seen=set(); total=0
    for name,data in streams:
        if not re.fullmatch(r'[a-zA-Z0-9._-]{1,128}',name) or name in ('.','..') or name.upper() in seen: raise ValueError('name')
        if not re.fullmatch(r'(?:[0-9a-f]{2})*',data): raise ValueError('encoding')
        seen.add(name.upper()); total+=len(data)//2
        if total>65536: raise ValueError('size')
    return total

class NamedStreamContract(unittest.TestCase):
    def test_zone_and_empty(self): self.assertEqual(validate([('Zone.Identifier','0102'),('empty','')]),2)
    def test_unsafe_names(self):
        for name in ('','..','x:y','x/y','x\\y','$DATA','a\x00b'):
            with self.assertRaises(ValueError): validate([(name,'00')])
    def test_collision(self):
        with self.assertRaises(ValueError): validate([('Zone',''),('zone','')])
    def test_directory(self):
        with self.assertRaises(ValueError): validate([('extra','')],True)
    def test_budgets_encoding(self):
        self.assertEqual(validate([('a','00'*65536)]),65536)
        for rows in ([('a','00'*65537)],[('a','0')],[('a','GG')],[(str(i),'') for i in range(17)]):
            with self.assertRaises(ValueError): validate(rows)
if __name__=='__main__': unittest.main()
