"""Independent state contract, not native authorization evidence."""
import unittest
import secrets
import hmac
class Pending:
    def __init__(self, caller, plan, issued=0):
        self.caller, self.plan, self.issued = caller, plan, issued
        self.challenge = secrets.token_bytes(32)
        self.used = False
    def consume(self, caller, plan, approved, challenge, now):
        if self.used: raise ValueError('used')
        self.used = True
        if not (approved and caller == self.caller and plan == self.plan and hmac.compare_digest(challenge,self.challenge) and 0 <= now-self.issued < 120): raise ValueError('denied')
        return plan
class Contract(unittest.TestCase):
    def setUp(self):
        self.c=('SID',1,42); self.p=('source-volume',1,4,'dest-volume',2,5); self.a=Pending(self.c,self.p)
    def test_exact(self): self.assertEqual(self.a.consume(self.c,self.p,True,self.a.challenge,119),self.p)
    def test_replay(self):
        self.a.consume(self.c,self.p,True,self.a.challenge,1)
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p,True,self.a.challenge,2)
    def test_changed_identity(self):
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p[:-1]+(6,),True,self.a.challenge,1)
    def test_changed_caller(self):
        with self.assertRaises(ValueError): self.a.consume(('SID',1,43),self.p,True,self.a.challenge,1)
    def test_expiry(self):
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p,True,self.a.challenge,120)
    def test_refusal_consumes(self):
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p,False,self.a.challenge,1)
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p,True,self.a.challenge,2)
    def test_challenge(self):
        with self.assertRaises(ValueError): self.a.consume(self.c,self.p,True,b'',1)
    def test_repository_header_change_refused(self):
        plan = self.p + ((2, 8, 'original-header-digest'),)
        pending = Pending(self.c, plan)
        with self.assertRaises(ValueError):
            pending.consume(self.c, self.p + ((2, 8, 'changed-header-digest'),),
                            True, pending.challenge, 1)

    def test_identical_header_copy_refused(self):
        plan = self.p + ((2, 8, 'original-header-digest'),)
        pending = Pending(self.c, plan)
        with self.assertRaises(ValueError):
            pending.consume(self.c, self.p + ((2, 9, 'original-header-digest'),),
                            True, pending.challenge, 1)
    def test_publication_directory_change_refused_with_same_header(self):
        binding = ((2, 8, 'header-digest'), (2, 10), (2, 11))
        plan = self.p + (binding,)
        for slot in (1, 2):
            with self.subTest(directory=slot):
                changed = list(binding)
                changed[slot] = (2, 12)
                pending = Pending(self.c, plan)
                with self.assertRaises(ValueError):
                    pending.consume(self.c, self.p + (tuple(changed),),
                                    True, pending.challenge, 1)
    def accept_with_writer(self, approved, challenge, before, after, lock_held=False):
        self.a.consume(self.c, self.p, approved, challenge, before)
        if lock_held:
            raise BlockingIOError('writer busy')
        self.acquired_writer = True
        try:
            if not 0 <= after-self.a.issued < 120:
                raise ValueError('expired during writer acquisition')
        except ValueError:
            self.acquired_writer = False
            raise

    def test_invalid_approval_does_not_acquire_writer(self):
        self.acquired_writer = False
        with self.assertRaises(ValueError):
            self.accept_with_writer(True, b'wrong', 1, 2)
        self.assertFalse(self.acquired_writer)

    def test_writer_contention_consumes_approval(self):
        with self.assertRaises(BlockingIOError):
            self.accept_with_writer(True, self.a.challenge, 1, 2, lock_held=True)
        with self.assertRaisesRegex(ValueError, 'used'):
            self.accept_with_writer(True, self.a.challenge, 2, 3)

    def test_expiry_during_writer_acquisition_releases_writer(self):
        self.acquired_writer = False
        with self.assertRaisesRegex(ValueError, 'expired'):
            self.accept_with_writer(True, self.a.challenge, 119, 120)
        self.assertFalse(self.acquired_writer)
    def test_added_removed_or_replaced_source_entry_refused(self):
        census = (((), 42), (('original.txt',), 43))
        plan = self.p + (census,)
        for changed in (census + ((('added.txt',), 44),),
                        census[:-1],
                        census[:-1] + ((('original.txt',), 45),)):
            with self.subTest(census=changed):
                pending = Pending(self.c, plan)
                with self.assertRaises(ValueError):
                    pending.consume(self.c, self.p + (changed,),
                                    True, pending.challenge, 1)
    def test_only_yes_can_consume_dialog_approval(self):
        for response in (0, 2, 7, -1, 1):
            with self.subTest(response=response):
                pending = Pending(self.c, self.p)
                with self.assertRaises(ValueError):
                    pending.consume(self.c, self.p, response == 6, pending.challenge, 1)
                with self.assertRaisesRegex(ValueError, 'used'):
                    pending.consume(self.c, self.p, True, pending.challenge, 2)

    def test_yes_after_dialog_approval_expiry_is_refused(self):
        with self.assertRaises(ValueError):
            self.a.consume(self.c, self.p, True, self.a.challenge, 120)
def decision_frame(challenge, scope, approved):
    return b'MSV1\x01\x02' + bytes((int(approved), 0)) + challenge + scope


class DecisionFrame(unittest.TestCase):
    def test_fixed_affirmative_layout(self):
        challenge, scope = bytes(range(32)), bytes(range(32, 64))
        frame = decision_frame(challenge, scope, True)
        self.assertEqual(frame.hex(), '4d53563101020100' + bytes(range(64)).hex())
        self.assertEqual(len(frame), 72)

    def test_refusal_wrong_scope_or_tampering_cannot_match(self):
        challenge, scope = b'c' * 32, b's' * 32
        expected = decision_frame(challenge, scope, True)
        self.assertFalse(hmac.compare_digest(expected, decision_frame(challenge, scope, False)))
        self.assertFalse(hmac.compare_digest(expected, decision_frame(challenge, b'x' * 32, True)))
        self.assertFalse(hmac.compare_digest(expected, expected[:-1]))
        self.assertFalse(hmac.compare_digest(expected, expected + b'\0'))
        for offset in range(len(expected)):
            altered = bytearray(expected)
            altered[offset] ^= 1
            self.assertFalse(hmac.compare_digest(expected, altered))
if __name__=='__main__': unittest.main(verbosity=2)
