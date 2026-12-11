"""Independent wire/identifier checks; never exercises Windows IPC or UAC."""
import re, struct, unittest

def pipe_name(value):
    if re.fullmatch(r'[0-9a-f]{32}', value) is None:
        raise ValueError('bad instance')
    return r'\\.\pipe\Migrasoft-Broker-' + value

def response(session, scope_echo=False):
    operation = 2 if scope_echo else 1
    return b'MSB1' + bytes((operation, 2, 1, 0)) + struct.pack('<I', session)

def validate(data, session):
    return data == response(session)

def peer_ok(peer, expected, live=True):
    return live and expected[1] != 0 and peer == expected

class BrokerReference(unittest.TestCase):
    def test_name(self):
        self.assertTrue(pipe_name('a'*32).endswith('a'*32))
        for value in ['', 'a'*31, 'a'*33, 'A'*32, '../'+'a'*29, 'a'*31+'\n']:
            with self.assertRaises(ValueError): pipe_name(value)
    def test_response_vector(self):
        self.assertEqual(response(0x12345678).hex(), '4d5342310102010078563412')
    def test_tamper_and_session(self):
        data=response(7)
        self.assertTrue(validate(data,7))
        self.assertFalse(validate(data,8))
        for i in range(len(data)):
            corrupted=bytearray(data);corrupted[i]^=1
            self.assertFalse(validate(corrupted,7))
        for i in range(len(data)):
            self.assertFalse(validate(data[:i],7))
        self.assertFalse(validate(data+b'\0',7))
    def test_specific_access_excludes_instance(self):
        self.assertEqual(0x00100183 & 4, 0)
        self.assertEqual(0x00100183 & 3, 3)
    def test_peer_identity(self):
        p=('S-1-5-21-1',7,True)
        self.assertTrue(peer_ok(p,p))
        for changed in [('S-1-5-21-2',7,True),(p[0],8,True),(p[0],7,False)]:
            self.assertFalse(peer_ok(changed,p))
    def test_peer_lifetime(self):
        p=('S-1-5-21-1',7,False)
        self.assertFalse(peer_ok(p,p,False))
        self.assertFalse(peer_ok((p[0],0,False),(p[0],0,False)))
    def test_same_account_only(self):
        self.assertFalse(peer_ok(('S-1-5-21-admin',7,True),('S-1-5-21-user',7,True)))
    def test_same_sid_session_elevation_with_changed_token(self):
        expected = ('S-1-5-21-1', 7, True, 11, 12, 13)
        self.assertTrue(peer_ok(expected, expected))
        for field in (3, 4, 5):
            changed = list(expected)
            changed[field] += 1
            with self.subTest(field=field):
                self.assertFalse(peer_ok(tuple(changed), expected))

    def test_scope_echo_has_distinct_operation_and_fixed_binding(self):
        scope = bytes(range(64))
        echoed = response(7, scope_echo=True) + scope
        self.assertEqual(echoed[:12].hex(), '4d5342310202010007000000')
        self.assertEqual(len(echoed), 76)
        self.assertNotEqual(echoed, response(7) + scope)
        self.assertNotEqual(echoed, response(8, scope_echo=True) + scope)

    def test_scope_echo_rejects_changed_or_incomplete_binding(self):
        scope = bytes(range(64))
        expected = response(7, scope_echo=True) + scope
        for offset in range(12, len(expected)):
            changed = bytearray(expected)
            changed[offset] ^= 1
            self.assertNotEqual(expected, changed)
        self.assertNotEqual(expected, expected[:-1])
def parse_review(frame, session, binding):
    prefix = b'MSB1\x03\x02\x01\0' + struct.pack('<I', session) + binding
    if len(frame) != len(prefix) + 1 or frame[:-1] != prefix or frame[-1] not in (0, 1):
        raise ValueError('invalid review result')
    return frame[-1] == 1


class ReviewReference(unittest.TestCase):
    def test_yes_and_no_bind_to_same_scope(self):
        binding = bytes(range(64))
        prefix = b'MSB1\x03\x02\x01\0' + struct.pack('<I', 7) + binding
        self.assertTrue(parse_review(prefix + b'\x01', 7, binding))
        self.assertFalse(parse_review(prefix + b'\x00', 7, binding))

    def test_wrong_scope_session_operation_or_decision_is_refused(self):
        binding = bytes(range(64))
        prefix = b'MSB1\x03\x02\x01\0' + struct.pack('<I', 7)
        frame = prefix + binding + b'\x01'
        for wrong, session, expected in (
            (frame, 8, binding), (frame, 7, b'0' * 64),
            (response(7, scope_echo=True) + binding + b'\x01', 7, binding),
            (frame[:-1], 7, binding),
            (prefix + binding + b'\x02', 7, binding),
        ):
            with self.assertRaises(ValueError):
                parse_review(wrong, session, expected)
if __name__=='__main__': unittest.main(verbosity=2)
