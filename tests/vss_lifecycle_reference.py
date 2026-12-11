"""Independent census and fault-cleanup acceptance policy model; does not execute VSS or C++."""
import unittest

def acceptable(expected, reported):
    instances = {instance for instance, _ in expected}
    return (0 < len(expected) <= 4096 and len(instances) == len(expected)
            and all(instance and writer_class for instance, writer_class in expected)
            and len(reported) == len(expected)
            and {(instance, writer_class) for instance, writer_class, _, _ in reported}
                == set(expected)
            and all(state in ('stable', 'waiting') and status == 0
                    for _, _, state, status in reported))


class Census(unittest.TestCase):
    def test_reordered(self):
        self.assertTrue(acceptable([('a', 'x'), ('b', 'y')],
                                   [('b', 'y', 'stable', 0), ('a', 'x', 'waiting', 0)]))

    def test_missing(self):
        self.assertFalse(acceptable([('a', 'x'), ('b', 'y')], [('a', 'x', 'stable', 0)]))

    def test_replacement(self):
        self.assertFalse(acceptable([('a', 'x')], [('b', 'x', 'stable', 0)]))

    def test_changed_class_with_same_instance(self):
        self.assertFalse(acceptable([('a', 'x')], [('a', 'y', 'stable', 0)]))

    def test_two_distinct_instances_of_same_class(self):
        self.assertTrue(acceptable([('a', 'x'), ('b', 'x')],
                                   [('a', 'x', 'stable', 0), ('b', 'x', 'waiting', 0)]))

    def test_duplicate(self):
        self.assertFalse(acceptable([('a', 'x'), ('b', 'y')], [('a', 'x', 'stable', 0)]*2))

    def test_failure(self):
        for state, status in [('stable', -1), ('stable', 1), ('unknown', 0)]:
            self.assertFalse(acceptable([('a', 'x')], [('a', 'x', state, status)]))

    def test_invalid_metadata(self):
        for ids in ([], [(None, 'x')], [('a', None)], [('a', 'x'), ('a', 'y')],
                    [(str(i), 'x') for i in range(4097)]):
            self.assertFalse(acceptable(ids, []))


def cleanup_accepted(exit_code, fault_reached, cleanup_confirmed, before, after,
                     binaries_unchanged=True, timed_out=False):
    return (exit_code == 10 and fault_reached and cleanup_confirmed
            and before == after and binaries_unchanged and not timed_out)


class FaultCleanup(unittest.TestCase):
    def test_intentional_refusal_with_confirmed_cleanup(self):
        inventory = (('preexisting-shadow',), ())
        self.assertTrue(cleanup_accepted(10, True, True, inventory, inventory))

    def test_unrelated_exit_or_missing_confirmation(self):
        for exit_code, fault, cleanup in ((0, True, True), (5, True, False),
                                          (10, False, True), (10, True, False)):
            with self.subTest(exit_code=exit_code, fault=fault, cleanup=cleanup):
                self.assertFalse(cleanup_accepted(exit_code, fault, cleanup, (), ()))

    def test_residual_snapshot_or_fixture_refused(self):
        before = (('preexisting-shadow',), ())
        for after in ((('preexisting-shadow', 'created-shadow'), ()),
                      (('preexisting-shadow',), ('test-fixture',)), ((), ())):
            self.assertFalse(cleanup_accepted(10, True, True, before, after))

    def test_changed_binaries_or_timeout_refused(self):
        self.assertFalse(cleanup_accepted(10, True, True, (), (), binaries_unchanged=False))
        self.assertFalse(cleanup_accepted(10, True, True, (), (), timed_out=True))

if __name__ == '__main__': unittest.main()
