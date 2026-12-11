"""Tests of the actual Python release-evidence tool, not native Rust tests."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location('release_evidence', Path(__file__).resolve().parents[1] / 'scripts/release-evidence.py')
E = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(E)

class Evidence(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'src'; self.root.mkdir()
        self.ev = Path(self.tmp.name) / 'evidence'; self.ev.mkdir()
        for d in E.SOURCE_DIRS:
            (self.root / d).mkdir(parents=True, exist_ok=True)
        for n in E.SOURCE_FILES:
            p = self.root / n; p.parent.mkdir(parents=True, exist_ok=True); p.write_text('fixture', encoding='utf-8')
        (self.root / 'Cargo.toml').write_text('[workspace.package]\nversion="0.10.17"\n', encoding='utf-8')
        (self.root / 'crates/lib.rs').write_text('fn fixture() {}', encoding='utf-8')
        for n in E.LOCKS:
            p = self.root / n; p.parent.mkdir(parents=True, exist_ok=True); p.write_text('synthetic lock fixture', encoding='utf-8')
            (self.ev / n.replace('/', '-')).write_bytes(p.read_bytes())
        E.write(self.ev / 'source-before.json', E.source_manifest(self.root))
        E.write(self.ev / 'source-identity.json', {'architecture':'AMD64','edition':'Professional','build':26100,'releaseEvidence':True,'visualCompare':True,'mutation':True})
        self.results = [{'gate':n,'status':'PASS','exit_code':0} for n in (*E.BASE_GATES, 'mutation-rust')]
        for row in self.results:
            (self.ev / (row['gate'] + '.txt')).write_text('synthetic test fixture\n', encoding='utf-8')
        (self.ev / 'rust-tests.txt').write_text('test result: ok. 3 passed; 0 failed; 0 ignored;', encoding='utf-8')
        self.artifact = self.ev / 'portable-target/release/migrasoft.exe'; self.artifact.parent.mkdir(parents=True)
        self.artifact.write_bytes(b'fixture, not a PE binary')
        E.write(self.ev / 'portable-exe-hash.json', {'Hash':E.sha(self.artifact)})

    def finish(self):
        with (self.ev / 'results.json').open('x',encoding='utf-8') as f: json.dump(self.results,f)
        E.seal(self.root,self.ev)

    def test_readiness_rejects_unquoted_comma_in_gate_status(self):
        register = self.root / 'qa/release-blockers.csv'
        register.write_text('area,source_status,execution_status,GA_requirement\n' +
                            ''.join(f'gate-{i},source only,NOT RUN,requirement\n' for i in range(24)) +
                            'VSS,writer checks, subtree checks,NOT RUN,real snapshots\n',
                            encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'malformed GA gate row'):
            E.readiness(self.root)

    def test_matching_synthetic_evidence_is_reviewable_not_ga(self):
        self.finish(); self.assertEqual(E.check(self.root,self.ev), [])
    def test_source_change_during_run_blocks_seal(self):
        (self.root / 'crates/lib.rs').write_text('changed',encoding='utf-8')
        with self.assertRaises(ValueError): self.finish()
    def test_source_change_after_run_blocks_review(self):
        self.finish(); (self.root / 'crates/lib.rs').write_text('changed',encoding='utf-8')
        self.assertTrue(any('different source' in e for e in E.check(self.root,self.ev)))
    def test_modified_log_blocks_review(self):
        self.finish(); (self.ev / 'rust-tests.txt').write_text('changed',encoding='utf-8')
        self.assertTrue(any('modified' in e for e in E.check(self.root,self.ev)))
    def test_missing_or_skipped_gate_blocks_review(self):
        self.results=[r for r in self.results if r['gate']!='portable-build']; self.finish()
        self.assertIn('missing successful native log: portable-build',E.check(self.root,self.ev))
    def test_artifact_tampering_blocks_review(self):
        self.finish(); self.artifact.write_bytes(b'changed')
        self.assertTrue(any('executable hash mismatch' in e for e in E.check(self.root,self.ev)))
    def test_newly_generated_lockfile_is_not_release_evidence(self):
        p=self.ev / 'source-before.json'; before=E.load(p);before['lockfiles'][E.LOCKS[0]]=None
        p.unlink();E.write(p,before); self.finish()
        self.assertTrue(any('lockfiles must exist before' in e for e in E.check(self.root,self.ev)))
    def test_zero_tests_is_not_native_test_evidence(self):
        (self.ev / 'rust-tests.txt').write_text('test result: ok. 0 passed; 0 failed;',encoding='utf-8'); self.finish()
        self.assertIn('no nonempty successful Rust test result found',E.check(self.root,self.ev))
    def test_duplicate_gate_rejected(self):
        self.results.append(self.results[0].copy());self.finish()
        with self.assertRaises(ValueError): E.check(self.root,self.ev)
    def test_generated_output_does_not_change_source_digest(self):
        before=E.source_manifest(self.root)
        out=self.root/'apps/desktop/node_modules/fixture';out.mkdir(parents=True);(out/'output.js').write_text('generated')
        self.assertEqual(E.source_manifest(self.root),before)

class VssEvidence(unittest.TestCase):
    finish = Evidence.finish

    def setUp(self):
        Evidence.setUp(self)
        wrapper = self.root / E.VSS_WRAPPER
        wrapper.parent.mkdir(parents=True)
        wrapper.write_bytes(b'synthetic acceptance wrapper')
        (self.ev / 'source-before.json').unlink()
        E.write(self.ev / 'source-before.json', E.source_manifest(self.root))
        self.hashes = {name: digit * 64 for name, digit in zip(E.VSS_BINARIES, 'ab')}
        (self.ev / 'vss-lab-build.txt').write_text(''.join(
            f'{name} SHA256 {digest.upper()}\r\n' for name, digest in self.hashes.items()
        ), encoding='utf-16')
        self.roundtrip = self.ev.parent / 'roundtrip'
        self.failure = self.ev.parent / 'failure'
        self.access = self.ev.parent / 'caller-access'
        self.denial = self.ev.parent / 'caller-denial'
        for folder, mode, code, markers in (
            (self.roundtrip, '--repository-lab', 0, [E.VSS_ROUNDTRIP, 'Writer status checks passed (capture-verified): 2']),
            (self.failure, '--cleanup-failure-lab', 10, [E.VSS_REFUSAL]),
            (self.access, '--caller-access-lab', 0, [E.VSS_ACCESS, 'Writer status checks passed (access-verified): 2']),
            (self.denial, '--caller-denial-lab', 0, [E.VSS_DENIED, 'Writer status checks passed (access-verified): 2']),
        ):
            folder.mkdir()
            inventory = {'snapshot_ids': ['00000000-0000-0000-0000-000000000001'], 'fixtures': []}
            E.write(folder / 'result.json', {
                'status': 'PASS', 'requester_mode': mode, 'exit_code': code,
                'expected_exit_code': code, 'timed_out': False, 'errors': [],
                'requester_pid': 4242, 'windows_build': 26100, 'architecture': 'AMD64',
                'volume': 'E:\\', 'wrapper_sha256': E.sha(wrapper),
                'binary_sha256': self.hashes, 'binary_sha256_after': self.hashes,
                'before': inventory, 'after': inventory,
            })
            (folder / 'stdout.txt').write_text('\n'.join(
                ['Writer status checks passed (prepared): 2', 'Writer status checks passed (snapshot-created): 2', *markers, E.VSS_CLEANUP]), encoding='utf-8')
            (folder / 'stderr.txt').write_bytes(b'')

    def check_runtime(self):
        E.check_vss_runtime(self.root, self.ev, self.roundtrip, self.failure)

    def change_run(self, folder, update):
        path = folder / 'result.json'
        result = E.load(path)
        update(result)
        path.unlink()
        E.write(path, result)

    def test_vss_accepts_matching_source_build_and_two_runtime_runs(self):
        self.finish()
        self.check_runtime()

    def test_vss_caller_access_requires_both_matching_outcomes(self):
        self.finish()
        args = (self.root, self.ev, self.roundtrip, self.failure)
        E.check_vss_runtime(*args, self.access, self.denial)
        with self.assertRaisesRegex(ValueError, 'both allow and deny'):
            E.check_vss_runtime(*args, self.access)
        log = self.denial / 'stdout.txt'
        log.write_text(log.read_text(encoding='utf-8').replace(E.VSS_DENIED, E.VSS_ACCESS), encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'requester log'):
            E.check_vss_runtime(*args, self.access, self.denial)

    def test_vss_rejects_changed_build_log(self):
        self.finish()
        (self.ev / 'vss-lab-build.txt').write_text('tampered log', encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'evidence files changed'):
            self.check_runtime()

    def test_vss_rejects_mismatched_runtime_binary(self):
        self.finish()
        self.change_run(self.failure, lambda run: run['binary_sha256_after'].update({E.VSS_BINARIES[0]: 'c' * 64}))
        with self.assertRaisesRegex(ValueError, 'hashes do not match'):
            self.check_runtime()

    def test_vss_rejects_residual_fixture(self):
        self.finish()
        self.change_run(self.failure, lambda run: run['after']['fixtures'].append('Migrasoft-VSS-Lab-residual'))
        with self.assertRaisesRegex(ValueError, 'inventory changed'):
            self.check_runtime()

    def test_vss_rejects_missing_roundtrip_log_marker(self):
        self.finish()
        (self.roundtrip / 'stdout.txt').write_text(E.VSS_CLEANUP, encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'requester log'):
            self.check_runtime()

    def test_vss_rejects_missing_preparation_checkpoint(self):
        self.finish()
        path = self.failure / 'stdout.txt'
        lines = path.read_text(encoding='utf-8').splitlines()
        path.write_text('\n'.join(lines[1:]), encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'requester log'):
            self.check_runtime()

    def test_vss_rejects_unordered_or_changed_writer_checkpoints(self):
        self.finish()
        path = self.roundtrip / 'stdout.txt'
        lines = path.read_text(encoding='utf-8').splitlines()
        with self.subTest('out of order'):
            path.write_text('\n'.join([lines[1], lines[0], *lines[2:]]), encoding='utf-8')
            with self.assertRaisesRegex(ValueError, 'requester log'):
                self.check_runtime()
        with self.subTest('changed count'):
            lines[1] = lines[1].replace(': 2', ': 3')
            path.write_text('\n'.join(lines), encoding='utf-8')
            with self.assertRaisesRegex(ValueError, 'requester log'):
                self.check_runtime()

    def test_vss_rejects_wrong_fault_result(self):
        self.finish()
        self.change_run(self.failure, lambda run: run.update(exit_code=0))
        with self.assertRaisesRegex(ValueError, 'runtime result'):
            self.check_runtime()

if __name__ == '__main__': unittest.main(verbosity=2)
