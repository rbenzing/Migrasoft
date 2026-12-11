"""Independent candidate and USN-range contracts; not native Windows/Rust tests."""
import re
import unittest


def guid_path(path):
    match = re.fullmatch(r'\\\\\?\\Volume\{([0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})\}\\([^\x00]*)', path)
    if not match or match[2].startswith('\\'):
        raise ValueError('invalid volume path')
    return match[1].lower(), match[2]


def candidate(source, destination):
    return (source[0].lower() != destination[0].lower() and source[1] != destination[1]
            and source[2] == 3 and destination[2] in (2, 3)
            and source[3].lower() == destination[3].lower() == 'ntfs')


def observe(start, fence, fetch):
    if not 0 <= start <= fence <= 2**63-1:
        raise ValueError('range')
    cursor, pages, records, scanned = start, 0, 0, 0
    identities = set()
    while cursor < fence:
        if pages == 128:
            raise ValueError('page budget')
        following, data = fetch(cursor)
        if not cursor < following <= 2**63-1 or len(data) > 16384:
            raise ValueError('page')
        pages += 1
        scanned += len(data)
        if scanned > 100000:
            raise ValueError('record budget')
        previous = cursor-1
        for usn, identity in data:
            if not previous < usn < following:
                raise ValueError('record')
            previous = usn
            if usn < fence:
                records += 1
                identities.add(identity)
        cursor = following
    return pages, records, len(identities)


class SnapshotPlanReference(unittest.TestCase):
    def test_guid_normalization(self):
        self.assertEqual(guid_path(r'\\?\Volume{ABCDEF12-1234-1234-1234-123456789ABC}\Users\A'),
                         ('abcdef12-1234-1234-1234-123456789abc', r'Users\A'))

    def test_reject_other_namespaces(self):
        for path in [r'C:\Data', r'\\?\UNC\server\share', r'\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy1', r'\\?\Volume{bad}\A']:
            with self.assertRaises(ValueError):
                guid_path(path)

    def test_volume_policy(self):
        source = ('a', 1, 3, 'NTFS')
        self.assertTrue(candidate(source, ('b', 2, 2, 'NTFS')))
        for destination in [('A', 2, 3, 'NTFS'), ('b', 1, 3, 'NTFS'), ('b', 2, 4, 'NTFS'), ('b', 2, 2, 'exFAT')]:
            self.assertFalse(candidate(source, destination))
        self.assertFalse(candidate(('a', 1, 2, 'NTFS'), ('b', 2, 3, 'NTFS')))

    def test_multi_page_fence(self):
        self.assertEqual(observe(10, 40, lambda c: (30, [(12, 1), (20, 1)]) if c == 10 else (50, [(31, 2), (40, 3)])), (2, 3, 2))

    def test_reject_stall_and_disorder(self):
        for fetch in [lambda c: (c, []), lambda c: (20, [(15, 1), (14, 2)]), lambda c: (20, [(20, 1)]), lambda c: (20, [(9, 1)])]:
            with self.assertRaises(ValueError):
                observe(10, 20, fetch)

    def test_budgets_and_empty_range(self):
        with self.assertRaises(ValueError):
            observe(0, 129, lambda c: (c+1, []))
        self.assertEqual(observe(10, 10, lambda c: self.fail('unexpected read')), (0, 0, 0))
        with self.assertRaises(ValueError):
            observe(20, 10, lambda c: self.fail('unexpected read'))


if __name__ == '__main__':
    unittest.main(verbosity=2)
