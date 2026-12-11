"""Independent policy fixtures, not execution of the Rust source."""
import pathlib
import tempfile
import unittest


def capture_flags(bits):
    if (bits & 0x10 and bits & 0xa00) or bits & 0xa00 == 0xa00:
        raise ValueError('unsupported storage semantics')


def changes(old, new, offset=0, limit=100):
    if not 1 <= limit <= 200 or offset < 0:
        raise ValueError('invalid page')
    result = []
    for name in sorted(old.keys() | new.keys()):
        a, b = old.get(name), new.get(name)
        if a is None: kind = 'added'
        elif b is None: kind = 'removed'
        elif a[0] != b[0]: kind = 'type_changed'
        elif a[1:4] != b[1:4]: kind = 'content_changed'
        elif a[4:] != b[4:]: kind = 'metadata_changed'
        else: continue
        result.append((name, kind))
    if offset > len(result): raise ValueError('invalid offset')
    page = result[offset:offset+limit]
    return len(result), page, offset + len(page) if offset + len(page) < len(result) else None


def fixture_scan(root):
    issues, visited = [], 0
    seen = set()
    for p in root.iterdir():
        visited += 1
        name = p.name.upper()
        if name in seen: issues.append('collision')
        seen.add(name)
        if p.is_symlink(): issues.append('link')
    return visited, issues


class Tests(unittest.TestCase):
    def test_sparse_compressed_directories_rejected_independently(self):
        for value in [0x210, 0x810, 0xa20]:
            with self.assertRaises(ValueError): capture_flags(value)
        for value in [0, 0x2027, 0x10, 0x80, 0x200, 0x220, 0x800, 0x820]: capture_flags(value)

    def test_comparison_content_and_metadata_precedence(self):
        a = (False, 'a', 1, (), 1, 'acl')
        b = (False, 'b', 1, (), 2, 'acl')
        c = (False, 'a', 1, (), 2, 'acl')
        d = (False, 'a', 1, ('stream',), 1, 'acl')
        old = dict(a=a, b=a, c=a, d=a, e=a, f=a)
        new = dict(a=b, b=c, c=d, d=(True, '', 0, (), 1, 'acl'), e=a, g=a)
        self.assertEqual(changes(old, new)[1], [('a','content_changed'),('b','metadata_changed'),('c','content_changed'),('d','type_changed'),('f','removed'),('g','added')])

    def test_page_boundaries(self):
        old = {}; new = {str(i).zfill(4): (False,'x',1,(),1,None) for i in range(201)}
        count, first, offset = changes(old,new,0,100)
        self.assertEqual((count,len(first),offset),(201,100,100))
        _, second, offset = changes(old,new,offset,100)
        _, last, offset = changes(old,new,offset,100)
        self.assertEqual((len(second),len(last),offset),(100,1,None))
        self.assertEqual(len(set(first+second+last)),201)
        for off, limit in [(202,100),(0,201),(0,0)]:
            with self.assertRaises(ValueError): changes(old,new,off,limit)

    def test_read_only_scan_does_not_follow_link(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp);(root/'A').write_bytes(b'a');(root/'a').write_bytes(b'b');(root/'link').symlink_to('/does-not-exist')
            before = sorted(p.name for p in root.iterdir())
            count, issues = fixture_scan(root)
            self.assertEqual(count,3);self.assertCountEqual(issues,['collision','link'])
            self.assertEqual(before,sorted(p.name for p in root.iterdir()));self.assertEqual((root/'A').read_bytes(),b'a')

    def test_case_only_change_reported_not_inferred_rename(self):
        a=(False,'a',1,(),1,None)
        self.assertEqual(changes({'A':a},{'a':a})[1],[('A','removed'),('a','added')])

if __name__=='__main__': unittest.main(verbosity=2)
