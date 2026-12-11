"""Independent VSS fixture contract tests; not a Windows VSS or Rust test."""
import hashlib
import re
import struct
import tempfile
import unittest
from pathlib import Path

PREFIX = r'\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy'
GUID = '{12345678-1234-1234-abCD-1234567890AB}'
LEAF = 'Migrasoft-VSS-Lab-' + GUID
GOOD = PREFIX + '12\\' + LEAF
MAIN = b'migrasoft snapshot original'
SECOND = b'migrasoft nested snapshot fixture'


def valid_path(path):
    if not path.startswith(PREFIX):
        return False
    match = re.fullmatch(r'([1-9][0-9]{0,9})\\Migrasoft-VSS-Lab-\{[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\}', path[len(PREFIX):])
    return bool(match and int(match[1]) <= 2**32 - 1)


def validate_tree(root):
    if root.is_symlink() or not root.is_dir():
        return False
    if set(p.name for p in root.iterdir()) != {'fixture.txt', 'nested'}:
        return False
    nested = root / 'nested'
    if nested.is_symlink() or not nested.is_dir() or set(p.name for p in nested.iterdir()) != {'second.txt'}:
        return False
    for path, expected in [(root / 'fixture.txt', MAIN), (nested / 'second.txt', SECOND)]:
        if path.is_symlink() or not path.is_file() or path.stat().st_size != len(expected):
            return False
        if hashlib.sha256(path.read_bytes()).digest() != hashlib.sha256(expected).digest():
            return False
    return True


class FixtureTests(unittest.TestCase):
    def test_exact_device_path(self):
        self.assertTrue(valid_path(GOOD))
        self.assertTrue(valid_path(GOOD.replace('Copy12', 'Copy4294967295')))

    def test_reject_other_namespaces_and_live_path(self):
        for p in [GOOD.replace('GLOBALROOT', 'UNC'), r'C:\\' + LEAF, GOOD.replace('HarddiskVolumeShadowCopy', 'HarddiskVolume')]:
            self.assertFalse(valid_path(p))

    def test_reject_ambiguous_suffixes(self):
        for p in [GOOD+'\\..', GOOD+'\\fixture.txt', GOOD+':stream', GOOD+'\\', GOOD.replace('abCD', 'abG0'), GOOD.replace('Copy12', 'Copy01'), GOOD.replace('Copy12', 'Copy0'), GOOD.replace('Copy12', 'Copy4294967296')]:
            self.assertFalse(valid_path(p))

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'nested').mkdir()
        (self.root / 'fixture.txt').write_bytes(MAIN)
        (self.root / 'nested/second.txt').write_bytes(SECOND)

    def test_exact_nested_fixture(self):
        self.assertTrue(validate_tree(self.root))

    def test_reject_post_snapshot_change(self):
        (self.root / 'fixture.txt').write_bytes(b'migrasoft live changed')
        self.assertFalse(validate_tree(self.root))
        (self.root / 'fixture.txt').write_bytes(MAIN)
        (self.root / 'after.txt').write_bytes(b'post-snapshot file')
        self.assertFalse(validate_tree(self.root))

    def test_reject_missing_and_symlink(self):
        (self.root / 'nested/second.txt').unlink()
        self.assertFalse(validate_tree(self.root))
        (self.root / 'nested/second.txt').symlink_to(self.root / 'fixture.txt')
        self.assertFalse(validate_tree(self.root))


def accepts_frame(frame):
    if len(frame) != 36 + len(MAIN) + len(SECOND) or frame[:4] != b'MVF2':
        return False
    times = struct.unpack('>QQQQ', frame[4:36])
    return all(0 < value < (1 << 63) for value in times) and frame[36:] == MAIN + SECOND


class PayloadReference(unittest.TestCase):
    def setUp(self):
        self.times = (133900000000000001, 133900000000000009, 31, 47)
        self.valid = b'MVF2' + struct.pack('>QQQQ', *self.times) + MAIN + SECOND

    def test_exact_verified_frame(self):
        self.assertTrue(accepts_frame(self.valid))

    def test_no_legacy_path_trailing_or_changed_payload(self):
        for frame in (GOOD.encode(), b'MVF1' + MAIN + SECOND,
                      b'BAD2' + self.valid[4:], self.valid[:36] + SECOND + MAIN,
                      self.valid[:-1], self.valid + b'\0',
                      self.valid[:36] + b'x' * len(MAIN) + SECOND):
            with self.subTest(frame=frame):
                self.assertFalse(accepts_frame(frame))

    def test_invalid_filetime_refused(self):
        for slot in range(4):
            for invalid in (0, 1 << 63, (1 << 64) - 1):
                times = list(self.times)
                times[slot] = invalid
                self.assertFalse(accepts_frame(b'MVF2' + struct.pack('>QQQQ', *times)
                                               + MAIN + SECOND))


if __name__ == '__main__':
    unittest.main(verbosity=2)
