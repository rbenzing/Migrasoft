"""Independent fixture/reference checks. These do not execute Migrasoft Rust or vendor import adapters."""
import hashlib, hmac, io, json, pathlib, sqlite3, subprocess, tarfile, tempfile, unittest, shutil


def digest(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for block in iter(lambda:f.read(65536),b''):
            h.update(block)
    return h.hexdigest()


def approval(key, root, items):
    # Independent model of the binding (not a BLAKE3 protocol vector).
    return hmac.digest(key,json.dumps([root,items],sort_keys=True).encode(),'sha256')


class Tests(unittest.TestCase):
    def test_multi_artifact_exact_hash(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'demo.tar'
            with tarfile.open(p,'w') as tar:
                info=tarfile.TarInfo('sample.txt');info.size=4;tar.addfile(info,io.BytesIO(b'demo'))
            a=digest(p)
            with p.open('ab') as f:f.write(b'changed')
            self.assertNotEqual(a,digest(p))
    def test_approval_binding(self):
        key=b'fixture key'; original=[{'kind':'wsl_tar','name':'demo.tar','size':5,'sha256':'a'*64,'path':'C:/Exports/demo.tar'}]
        a=approval(key,'repo-a',original)
        for field,value in [('kind','docker_images'),('name','other.tar'),('size',6),('sha256','b'*64),('path','D:/demo.tar')]:
            self.assertNotEqual(a,approval(key,'repo-a',[{**original[0],field:value}]))
        self.assertNotEqual(a,approval(key,'repo-b',original))
        self.assertNotEqual(a,approval(b'other key','repo-a',original))
    def test_sqlite_native_consistent_export_fixture(self):
        # Actual SQLite backup API: committed WAL rows must be present in standalone output.
        with tempfile.TemporaryDirectory() as d:
            src=pathlib.Path(d)/'source.db';out=pathlib.Path(d)/'export.db'
            with sqlite3.connect(src) as conn:
                self.assertEqual(conn.execute('PRAGMA journal_mode=WAL').fetchone()[0],'wal')
                conn.execute('CREATE TABLE fixtures(value TEXT)');conn.commit()
                conn.execute("INSERT INTO fixtures VALUES ('committed')");conn.commit()
                self.assertTrue(pathlib.Path(str(src)+'-wal').exists())
                with sqlite3.connect(out) as dst:conn.backup(dst)
                conn.execute("INSERT INTO fixtures VALUES ('later')");conn.commit()
                with sqlite3.connect(out) as restored:
                    self.assertEqual(restored.execute('PRAGMA integrity_check').fetchone(),('ok',))
                    self.assertEqual(restored.execute('SELECT value FROM fixtures').fetchall(),[('committed',)])
                self.assertTrue(out.read_bytes().startswith(b'SQLite format 3\0'))
    @unittest.skipUnless(shutil.which('git'),'git unavailable')
    def test_git_native_bundle_fixture(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d);repo=p/'repo';clone=p/'clone';bundle=p/'repo.bundle';repo.mkdir()
            def git(*args,cwd=repo):return subprocess.run(['git',*args],cwd=cwd,check=True,capture_output=True,text=True).stdout
            git('init','-q');git('config','user.email','fixture@example.invalid');git('config','user.name','Fixture');(repo/'demo.txt').write_text('fixture');git('add','demo.txt');git('commit','-qm','fixture');head=git('rev-parse','HEAD').strip();git('bundle','create',str(bundle),'--all');git('bundle','verify',str(bundle));self.assertIn(bundle.read_bytes().split(b'\n',1)[0],[b'# v2 git bundle',b'# v3 git bundle']);git('clone','-q',str(bundle),str(clone),cwd=p);self.assertEqual(git('rev-parse','HEAD',cwd=clone).strip(),head);self.assertEqual((clone/'demo.txt').read_text(),'fixture')

if __name__=='__main__': unittest.main(verbosity=2)
