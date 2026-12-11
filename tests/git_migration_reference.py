"""Independent Git vendor command fixtures (not execution of Rust adapter)."""
import hashlib, os, pathlib, shutil, subprocess, tempfile, unittest
GIT=shutil.which('git')

@unittest.skipUnless(GIT, 'Git not available')
class GitMigration(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(); self.addCleanup(self.temp.cleanup)
        self.root=pathlib.Path(self.temp.name); self.source=self.root/'source'; self.stage=self.root/'stage'; self.stage.mkdir(); self.hooks=self.stage/'no-hooks';self.hooks.mkdir(); self.bundle=self.stage/'repository.bundle';self.target=self.root/'recovered.git'
        self.run_git('init','-q',self.source)
        (self.source/'tracked.txt').write_text('committed')
        self.run_git('add','tracked.txt',repo=self.source)
        self.run_git('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','initial',repo=self.source)
        self.run_git('branch','second',repo=self.source);self.run_git('tag','v1',repo=self.source)
    def run_git(self,*args,repo=None,local=False,check=True):
        env={k:v for k,v in os.environ.items() if not k.upper().startswith('GIT_')}
        env.update(GIT_CONFIG_NOSYSTEM='1',GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT='0',GIT_NO_REPLACE_OBJECTS='1',GIT_NO_LAZY_FETCH='1',GIT_OPTIONAL_LOCKS='0',GIT_ALLOW_PROTOCOL='file' if local else '')
        command=[GIT,'-c','protocol.allow=never','-c','credential.helper=','-c','fetch.recurseSubmodules=false','-c','gc.auto=0','-c',f'core.hooksPath={self.hooks}']
        if repo is not None: command+=['-C',str(repo)]
        return subprocess.run([*command,*map(str,args)],cwd=self.root,env=env,check=check,capture_output=True,timeout=30)
    def export(self):
        self.run_git('bundle','create',self.bundle,'--all',repo=self.source)
        self.run_git('bundle','verify',self.bundle,repo=self.source)
    def refs(self,repo):return set(self.run_git('show-ref','--head',repo=repo).stdout.splitlines())
    def restore(self):
        self.run_git('clone','--mirror','--no-local','--no-hardlinks','--template=','--no-recurse-submodules','--',self.bundle,self.target,local=True)
        self.run_git('fsck','--full','--strict','--no-reflogs',repo=self.target)
        self.run_git('config','--local','--remove-section','remote.origin',repo=self.target)
    def test_all_refs_and_bare_mirror(self):
        self.export();self.assertEqual(self.refs(self.source),set(self.run_git('bundle','list-heads',self.bundle).stdout.splitlines()));self.restore();self.assertEqual(self.refs(self.source),self.refs(self.target));self.assertEqual(self.run_git('rev-parse','--is-bare-repository',repo=self.target).stdout.strip(),b'true');self.assertEqual(self.run_git('remote',repo=self.target).stdout,b'')
    def test_dirty_worktree_is_not_captured_or_checked_out(self):
        (self.source/'tracked.txt').write_text('uncommitted');(self.source/'untracked.txt').write_text('private untracked')
        self.export();self.restore();self.assertFalse((self.target/'tracked.txt').exists());self.assertEqual(self.run_git('show','HEAD:tracked.txt',repo=self.target).stdout,b'committed');self.assertNotEqual(self.run_git('show','HEAD:untracked.txt',repo=self.target,check=False).returncode,0)
    def test_existing_destination_not_replaced_by_git(self):
        self.export();self.target.mkdir();sentinel=self.target/'sentinel';sentinel.write_text('keep');r=self.run_git('clone','--mirror','--',self.bundle,self.target,local=True,check=False);self.assertNotEqual(r.returncode,0);self.assertEqual(sentinel.read_text(),'keep')
    def test_bundle_hash_changes_on_tamper(self):
        self.export();a=hashlib.sha256(self.bundle.read_bytes()).hexdigest();b=bytearray(self.bundle.read_bytes());b[-1]^=1;self.bundle.write_bytes(b);self.assertNotEqual(a,hashlib.sha256(self.bundle.read_bytes()).hexdigest())
    def test_incremental_bundle_requires_history(self):
        (self.source/'tracked.txt').write_text('new');self.run_git('add','tracked.txt',repo=self.source);self.run_git('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','second',repo=self.source)
        self.run_git('bundle','create',self.bundle,'HEAD~1..HEAD',repo=self.source)
        r=self.run_git('clone','--mirror','--',self.bundle,self.target,local=True,check=False);self.assertNotEqual(r.returncode,0)
    def test_sha256_bundle_roundtrip(self):
        self.source=self.root/'sha256';self.run_git('init','--object-format=sha256',self.source)
        (self.source/'tracked.txt').write_text('sha256 fixture');self.run_git('add','tracked.txt',repo=self.source)
        self.run_git('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','initial',repo=self.source)
        self.export();self.restore();self.assertEqual(self.refs(self.source),self.refs(self.target))
        self.assertEqual(self.run_git('rev-parse','--show-object-format',repo=self.target).stdout.strip(),b'sha256')
        self.assertTrue(all(len(line.split()[0])==64 for line in self.refs(self.target)))
    def test_nonlocal_protocol_disabled(self):
        r=self.run_git('ls-remote','https://example.invalid/repo',check=False);self.assertNotEqual(r.returncode,0);self.assertIn(b'transport',r.stderr)

if __name__=='__main__':unittest.main(verbosity=2)
