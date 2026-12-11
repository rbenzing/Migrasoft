"""Independent guard-composition policy model; not native execution."""
import unittest
from dataclasses import dataclass, replace

@dataclass(frozen=True)
class Observation:
    volume: str
    serial: int
    index: int
    relative: str
    attributes: int = 16

class Guard:
    def __init__(self, original):
        self.original = original
    def observe(self, pinned, reopened, ancestors_ok=True, *, source_list_allowed=True,
                token_unchanged=True, canonical=None,
                destination_add_file=True, destination_add_directory=True):
        if canonical is None:
            canonical = reopened
        if not (ancestors_ok and source_list_allowed and token_unchanged
                and destination_add_file and destination_add_directory):
            raise PermissionError('access or caller changed')
        if any(path != self.original for path in (pinned, reopened, canonical)):
            raise PermissionError('changed directory')
        return self.original

class Contract(unittest.TestCase):
    def setUp(self):
        self.original = Observation('volume-a', 1, 42, 'Users\\Example')
        self.guard = Guard(self.original)
    def test_exact(self):
        self.assertEqual(self.guard.observe(self.original, self.original), self.original)
    def test_reopened_alias(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, replace(self.original, index=43))
    def test_pinned_changed(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(replace(self.original, attributes=1040), self.original)
    def test_volume_changed(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, replace(self.original, volume='volume-b'))
    def test_ancestor_failure(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, self.original, False)

    def test_metadata_access_is_insufficient(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, self.original, source_list_allowed=False)

    def test_replacement_token_refused(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, self.original, token_unchanged=False)

    def test_canonical_alias_changed(self):
        with self.assertRaises(PermissionError):
            self.guard.observe(self.original, self.original,
                               canonical=replace(self.original, index=43))

    def test_destination_must_allow_files_and_subdirectories(self):
        for allows_file, allows_directory in ((False, True), (True, False), (False, False)):
            with self.subTest(file=allows_file, directory=allows_directory):
                with self.assertRaises(PermissionError):
                    self.guard.observe(self.original, self.original,
                                       destination_add_file=allows_file,
                                       destination_add_directory=allows_directory)

if __name__ == '__main__':
    unittest.main(verbosity=2)
