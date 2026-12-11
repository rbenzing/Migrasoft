"""Independent policy checks plus static guard assertions; not PowerShell execution."""
import pathlib,re,unittest
SCRIPT=(pathlib.Path(__file__).resolve().parents[1]/'scripts/windows-provision-profile.ps1').read_text()
def name_ok(n):
    return bool(re.fullmatch(r'[A-Za-z][A-Za-z0-9_-]{0,19}',n)) and not re.fullmatch(r'Administrator|Guest|DefaultAccount|WDAGUtilityAccount|SYSTEM|CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]',n,re.I)
def sid_ok(s):
    m=re.fullmatch(r'S-1-5-21-(0|[1-9][0-9]{0,9})-(0|[1-9][0-9]{0,9})-(0|[1-9][0-9]{0,9})-([1-9][0-9]{3,9})',s)
    return bool(m and all(int(x)<=2**32-1 for x in m.groups()))
class Policy(unittest.TestCase):
    def test_names(self):
        self.assertTrue(name_ok('Alice_2'))
        for n in ['Administrator','gUeSt','CON','COM9','a b','a;whoami','a'*21,'a\n']: self.assertFalse(name_ok(n))
    def test_sids(self):
        self.assertTrue(sid_ok('S-1-5-21-1-2-3-1000'))
        for s in ['S-1-5-18','S-1-5-21-01-2-3-1000','S-1-5-21-4294967296-2-3-1000','S-1-5-21-1-2-3-999']: self.assertFalse(sid_ok(s))
    def test_preview_before_mutation(self):
        self.assertLess(SCRIPT.index('if (-not $Apply)'),SCRIPT.index('New-LocalUser'))
        self.assertLess(SCRIPT.index('Approval mismatch'),SCRIPT.index('New-LocalUser'))
    def test_disabled_then_verified(self):
        self.assertIn('-Password $password -Disabled',SCRIPT)
        self.assertLess(SCRIPT.index('Unexpected local group membership'),SCRIPT.index('Enable-LocalUser'))
        self.assertIn('Disable-LocalUser -SID $sid',SCRIPT)
    def test_no_password_argument_or_delete(self):
        self.assertIn('-AsSecureString',SCRIPT)
        self.assertNotIn('Remove-LocalUser',SCRIPT)
        self.assertIn('$password.Dispose()',SCRIPT)
if __name__=='__main__': unittest.main()
