"""Independent recovery semantics fixtures; not tests of the Rust implementation."""
import hashlib, hmac, json, os, pathlib, tempfile, unittest
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.exceptions import InvalidTag

KEY=bytes(range(32))

def approval(repo,dest,items):
    return hmac.new(KEY,json.dumps([repo,dest,items],separators=(',',':')).encode(),hashlib.sha256).hexdigest()

def seal(value):
    nonce=os.urandom(12)
    return nonce+AESGCM(KEY).encrypt(nonce,value,b'workflow-reference-v1')

def unseal(data):
    return AESGCM(KEY).decrypt(data[:12],data[12:],b'workflow-reference-v1')

class WorkflowReference(unittest.TestCase):
    def test_order_destination_and_repository_binding(self):
        a=approval('repo','dest',['one','two'])
        for args in [('repo','dest',['two','one']),('repo','other',['one','two']),('other','dest',['one','two'])]:
            self.assertNotEqual(a,approval(*args))

    def test_encrypted_receipt_rejects_tamper_and_wrong_step(self):
        p=approval('repo','dest',['one','two']);one=f'done:{p}:one'.encode();two=f'done:{p}:two'.encode()
        data=seal(one);self.assertEqual(unseal(data),one);self.assertNotEqual(unseal(data),two)
        corrupted=bytearray(data);corrupted[-1]^=1
        with self.assertRaises(InvalidTag):unseal(bytes(corrupted))

    def test_new_root_refuses_existing_data(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d)/'review';root.mkdir();(root/'keep').write_bytes(b'original')
            with self.assertRaises(FileExistsError):root.mkdir()
            self.assertEqual((root/'keep').read_bytes(),b'original')

    def test_separate_generation_directories_preserve_both_versions(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);a=root/'generation-one';b=root/'generation-two'
            a.mkdir();b.mkdir();(a/'file').write_bytes(b'one');(b/'file').write_bytes(b'two')
            self.assertEqual((a/'file').read_bytes(),b'one');self.assertEqual((b/'file').read_bytes(),b'two')

    def test_abandonment_record_preserves_recovered_data(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);f=root/'data';f.write_bytes(b'keep');p=approval('repo','dest',['one'])
            record=root/'abandoned';record.write_bytes(seal(f'abandoned:{p}'.encode()))
            self.assertEqual(unseal(record.read_bytes()),f'abandoned:{p}'.encode());self.assertEqual(f.read_bytes(),b'keep')

    def test_missing_committed_child_is_not_pending(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);receipt=root/'done-one';receipt.write_bytes(seal(b'done:plan:one'))
            self.assertTrue(receipt.exists());self.assertFalse((root/'generation-one').exists())
            self.assertEqual(unseal(receipt.read_bytes()),b'done:plan:one')
            # A receipt with missing output is an inconsistent state, not authorization to recreate it.
            self.assertTrue(receipt.exists() and not (root/'generation-one').exists())

if __name__=='__main__':unittest.main(verbosity=2)
