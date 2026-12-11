#!/usr/bin/env python3
"""Readiness/evidence guard. No gate is marked VERIFIED by this tool.

The evidence is a locally collected, unsigned record, not independent attestation.
Use Python 3.11+. Never execute or import a supplied evidence file.
"""
from __future__ import annotations
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
LOCKS = ('Cargo.lock', 'apps/desktop/package-lock.json', 'apps/desktop/src-tauri/Cargo.lock')
SOURCE_DIRS = ('.github', 'agents', 'apps', 'crates', 'docs', 'fixtures', 'labs', 'schemas', 'scripts', 'tests')
SOURCE_FILES = ('Cargo.toml', 'LICENSE', '.gitignore', 'qa/acceptance.csv', 'qa/poc-gates.csv')
# Mutable status reports are not build inputs; recording a reviewed gate does not
# invalidate evidence from the same version and unchanged executable source.
STATUS_FILES = {'docs/PHASE-TRACKER.md', 'docs/SESSION-HANDOFF.md'}
SKIP_DIRS = {'target', 'node_modules', 'dist', '__pycache__', 'playwright-report', 'test-results', 'lab-output', 'mutants.out', '.git', '.venv', 'coverage'}
SKIP_SUFFIXES = {'.exe', '.obj', '.pdb', '.pyc', '.tsbuildinfo'}
BASE_GATES = ('node-version', 'npm-version', 'rust-version', 'rust-tests', 'rust-clippy', 'desktop-build', 'tauri-broker-check', 'portable-build', 'vss-lab-build', 'browser-ui')
# This is only a subset of automated GA requirements. Physical, manual and
# independent acceptance remain explicit release-blocker register entries.


def sha(path: Path) -> str:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'not a regular evidence/source file: {path.name}')
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def source_manifest(root: Path) -> dict:
    files = set(SOURCE_FILES)
    for dirname in SOURCE_DIRS:
        folder = root / dirname
        if not folder.is_dir() or folder.is_symlink():
            raise ValueError(f'missing or linked source directory: {dirname}')
        # Prune generated directories, rather than recursively walking node_modules.
        import os
        for base, dirs, names in os.walk(folder, followlinks=False):
            for d in dirs:
                if d not in SKIP_DIRS and (Path(base) / d).is_symlink():
                    raise ValueError('linked source directory')
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not (Path(base).relative_to(root).as_posix() == 'apps/desktop/src-tauri' and d == 'gen'))
            for name in names:
                p = Path(base) / name
                rel = p.relative_to(root).as_posix()
                if rel not in LOCKS and rel not in STATUS_FILES and p.suffix.lower() not in SKIP_SUFFIXES:
                    files.add(rel)
    hashes = {name: sha(root / name) for name in sorted(files)}
    locks = {name: sha(root / name) if (root / name).is_file() else None for name in LOCKS}
    version = tomllib.loads((root / 'Cargo.toml').read_text(encoding='utf-8'))['workspace']['package']['version']
    digest = hashlib.sha256(json.dumps(hashes, sort_keys=True, separators=(',', ':')).encode()).hexdigest()
    return {'version': version, 'source_sha256': digest, 'files': hashes, 'lockfiles': locks}


def load(path: Path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 32 * 1024 * 1024:
        raise ValueError(f'missing, linked or oversized JSON: {path.name}')
    return json.loads(path.read_text(encoding='utf-8-sig'))


def write(path: Path, obj: dict):
    # Evidence is append-only by convention; reject accidental overwrite.
    with path.open('x', encoding='utf-8', newline='\n') as f:
        json.dump(obj, f, indent=2, sort_keys=True)
        f.write('\n')


def evidence_hashes(folder: Path) -> dict:
    names = {'source-before.json', 'source-identity.json', 'results.json'}
    names.update(p.name for p in folder.glob('*.txt'))
    names.update(p.name for p in folder.glob('*-hash.json'))
    names.update(name.replace('/', '-') for name in LOCKS if (folder / name.replace('/', '-')).exists())
    return {name: sha(folder / name) for name in sorted(names)}


def seal(root: Path, folder: Path):
    before = load(folder / 'source-before.json')
    after = source_manifest(root)
    if before['files'] != after['files'] or before['source_sha256'] != after['source_sha256'] or before['version'] != after['version']:
        raise ValueError('source changed during the native run; discard results and rerun')
    write(folder / 'evidence-index.json', {'schema': 1, 'source_after': after, 'files': evidence_hashes(folder)})


def check(root: Path, folder: Path) -> list[str]:
    errors = []
    idx = load(folder / 'evidence-index.json')
    if idx.get('schema') != 1 or idx.get('files') != evidence_hashes(folder):
        errors.append('evidence files missing, added or modified')
    before = load(folder / 'source-before.json')
    after = idx['source_after']
    current = source_manifest(root)
    if current != after:
        errors.append('evidence belongs to a different source or dependency set')
    if before['files'] != after['files'] or before['source_sha256'] != after['source_sha256'] or before['version'] != after['version']:
        errors.append('source changed during run')
    if before['lockfiles'] != after['lockfiles'] or any(not after['lockfiles'].get(name) for name in LOCKS):
        errors.append('all three lockfiles must exist before the run and remain unchanged')
    for name in LOCKS:
        copy = folder / name.replace('/', '-')
        if not copy.is_file() or sha(copy) != after['lockfiles'].get(name):
            errors.append(f'lockfile evidence mismatch: {name}')
    meta = load(folder / 'source-identity.json')
    if meta.get('architecture') != 'AMD64' or meta.get('releaseEvidence') is not True:
        errors.append('native x64 release-evidence mode required')
    # Windows 11 is build 22000 or higher, not an arbitrary Windows NT host.
    if not isinstance(meta.get('build'), int) or meta['build'] < 22000:
        errors.append('Windows 11 native lab build not recorded')
    if meta.get('edition') not in ('Core', 'CoreSingleLanguage', 'CoreCountrySpecific', 'Professional'):
        errors.append('Windows 11 Home/Pro edition evidence required')
    if meta.get('visualCompare') is not True or meta.get('mutation') is not True:
        errors.append('visual comparison and Rust mutation run were not requested')
    results = load(folder / 'results.json')
    if not isinstance(results, list):
        raise ValueError('results must be an array')
    gates = {}
    for row in results:
        name = row.get('gate')
        if not isinstance(name, str) or name in gates:
            raise ValueError('duplicate or invalid gate record')
        gates[name] = row
        if row.get('status') == 'FAIL_OR_BLOCKED':
            errors.append(f'failed or blocked: {name}')
    for name in (*BASE_GATES, 'mutation-rust'):
        row = gates.get(name, {})
        log = folder / (name + '.txt')
        if row.get('status') != 'PASS' or type(row.get('exit_code')) is not int or row['exit_code'] != 0 or not log.is_file() or log.stat().st_size == 0:
            errors.append(f'missing successful native log: {name}')
    artifact_meta = load(folder / 'portable-exe-hash.json')
    artifact = folder / 'portable-target' / 'release' / 'migrasoft.exe'
    recorded = artifact_meta.get('Hash', '')
    if not re.fullmatch(r'[A-Fa-f0-9]{64}', recorded) or not artifact.is_file() or sha(artifact) != recorded.lower():
        errors.append('portable executable hash mismatch or artifact unavailable')
    # Exit code alone is not sufficient evidence of nonempty native test execution.
    log = folder / 'rust-tests.txt'
    if log.is_file():
        raw = log.read_bytes()
        output = raw.decode('utf-16' if raw.startswith((b'\xff\xfe', b'\xfe\xff')) else 'utf-8-sig', errors='replace')
        if not re.search(r'test result: ok\.\s+[1-9][0-9]* passed;', output):
            errors.append('no nonempty successful Rust test result found')
    return errors


VSS_BINARIES = ('vss-lab.exe', 'vss_repository_lab.exe')
VSS_WRAPPER = 'labs/vss/run-repository-acceptance.ps1'
VSS_CLEANUP = 'Lab requester cleanup returned success. Verify snapshot inventory separately.'
VSS_REFUSAL = 'Injected synthetic capture refusal reached.'
VSS_ROUNDTRIP = ('VSS repository lab: encrypted capture, verify, export, import and restoration '
                 'matched the synthetic snapshot bytes and file timestamps.')

VSS_ACCESS = 'Limited token listed and read the verified synthetic shadow fixture.'
VSS_DENIED = 'Limited token denied at the protected shadow fixture before any content read.'
VSS_RUNS = {
    '--repository-lab': (0, [VSS_ROUNDTRIP, 'capture-verified']),
    '--cleanup-failure-lab': (10, [VSS_REFUSAL]),
    '--caller-access-lab': (0, [VSS_ACCESS, 'access-verified']),
    '--caller-denial-lab': (0, [VSS_DENIED, 'access-verified']),
}


def lab_log(path: Path) -> str:
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 1024 * 1024:
        raise ValueError(f'missing, linked or oversized VSS log: {path.name}')
    raw = path.read_bytes()
    encoding = 'utf-16' if raw.startswith((b'\xff\xfe', b'\xfe\xff')) else 'utf-8-sig'
    return raw.decode(encoding)


def vss_build_hashes(root: Path, folder: Path) -> tuple[dict, str]:
    index = load(folder / 'evidence-index.json')
    before = load(folder / 'source-before.json')
    current = source_manifest(root)
    if index.get('schema') != 1 or index.get('files') != evidence_hashes(folder):
        raise ValueError('VSS build evidence files changed')
    if index.get('source_after') != current or before != current:
        raise ValueError('VSS build evidence belongs to different source or dependencies')
    build_meta = load(folder / 'source-identity.json')
    if build_meta.get('architecture') != 'AMD64' or type(build_meta.get('build')) is not int or build_meta['build'] < 22000:
        raise ValueError('VSS build evidence requires a Windows 11 x64 build')
    results = load(folder / 'results.json')
    rows = [row for row in results if row.get('gate') == 'vss-lab-build']
    if len(rows) != 1 or rows[0].get('status') != 'PASS' or type(rows[0].get('exit_code')) is not int or rows[0]['exit_code'] != 0:
        raise ValueError('missing successful VSS build gate')
    log = lab_log(folder / 'vss-lab-build.txt').splitlines()
    hashes = {}
    for name in VSS_BINARIES:
        pattern = re.compile(rf'{re.escape(name)} SHA256 ([0-9a-fA-F]{{64}})')
        matches = [match[1] for line in log if (match := pattern.fullmatch(line))]
        if len(matches) != 1:
            raise ValueError(f'missing or ambiguous build hash: {name}')
        hashes[name] = matches[0].lower()
    return hashes, current['files'][VSS_WRAPPER]


def vss_inventory(value: dict) -> tuple[frozenset, frozenset]:
    if not isinstance(value, dict) or set(value) != {'snapshot_ids', 'fixtures'}:
        raise ValueError('missing or invalid VSS inventory')
    snapshots, fixtures = value['snapshot_ids'], value['fixtures']
    guid = r'[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}'
    for entries, pattern in ((snapshots, guid), (fixtures, r'Migrasoft-VSS-Lab-[^\r\n\\/]+')):
        if not isinstance(entries, list) or any(
            not isinstance(item, str) or not re.fullmatch(pattern, item, re.IGNORECASE)
            for item in entries
        ) or len(set(item.casefold() for item in entries)) != len(entries):
            raise ValueError('invalid or duplicate VSS inventory entry')
    return frozenset(item.casefold() for item in snapshots), frozenset(item.casefold() for item in fixtures)


def check_vss_run(folder: Path, hashes: dict, wrapper: str, mode: str):
    code, outcome = VSS_RUNS[mode]
    run = load(folder / 'result.json')
    if (run.get('status') != 'PASS' or run.get('requester_mode') != mode
        or type(run.get('exit_code')) is not int or run['exit_code'] != code
        or type(run.get('expected_exit_code')) is not int or run['expected_exit_code'] != code
        or run.get('timed_out') is not False or run.get('errors') != []
        or type(run.get('requester_pid')) is not int or run['requester_pid'] <= 0
        or type(run.get('windows_build')) is not int or run['windows_build'] < 22000
        or run.get('architecture') != 'AMD64'
        or not isinstance(run.get('volume'), str) or not re.fullmatch(r'[A-Z]:\\', run['volume'])):
        raise ValueError(f'{mode}: runtime result is incomplete or failed')
    for field in ('binary_sha256', 'binary_sha256_after'):
        reported = run.get(field)
        if (not isinstance(reported, dict) or set(reported) != set(hashes)
            or any(not isinstance(reported[name], str) or reported[name].lower() != digest
                   for name, digest in hashes.items())):
            raise ValueError(f'{mode}: executable hashes do not match the build')
    if not isinstance(run.get('wrapper_sha256'), str) or run['wrapper_sha256'].lower() != wrapper:
        raise ValueError(f'{mode}: acceptance wrapper differs from source')
    if vss_inventory(run.get('before')) != vss_inventory(run.get('after')):
        raise ValueError(f'{mode}: VSS inventory changed')
    stdout = lab_log(folder / 'stdout.txt').splitlines()
    stderr = lab_log(folder / 'stderr.txt')
    writer_prefix = 'Writer status checks passed ('
    markers = []
    counts = set()
    for line in stdout:
        if line.startswith(writer_prefix):
            match = re.fullmatch(r'Writer status checks passed \(([a-z-]+)\): ([1-9][0-9]*)', line)
            if not match:
                raise ValueError(f'{mode}: malformed writer checkpoint in requester log')
            markers.append(match[1])
            counts.add(match[2])
        elif line in (VSS_ROUNDTRIP, VSS_REFUSAL, VSS_ACCESS, VSS_DENIED, VSS_CLEANUP):
            markers.append(line)
    expected = ['prepared', 'snapshot-created', *outcome, VSS_CLEANUP]
    if stderr.strip() or markers != expected or len(counts) != 1:
        raise ValueError(f'{mode}: requester log does not confirm writer status, outcome and cleanup')


def check_vss_runtime(root: Path, build: Path, roundtrip: Path, failure: Path,
                      caller_access: Path | None = None, caller_denial: Path | None = None):
    if (caller_access is None) != (caller_denial is None):
        raise ValueError('VSS caller access evidence requires both allow and deny runs')
    hashes, wrapper = vss_build_hashes(root, build)
    check_vss_run(roundtrip, hashes, wrapper, '--repository-lab')
    check_vss_run(failure, hashes, wrapper, '--cleanup-failure-lab')
    if caller_access is not None and caller_denial is not None:
        check_vss_run(caller_access, hashes, wrapper, '--caller-access-lab')
        check_vss_run(caller_denial, hashes, wrapper, '--caller-denial-lab')


def readiness(root: Path) -> dict:
    with (root / 'qa/release-blockers.csv').open(encoding='utf-8-sig', newline='') as f:
        rows = list(csv.DictReader(f))
    if len(rows) != 25 or len({r['area'] for r in rows}) != 25:
        raise ValueError('expected 25 unique original GA gates')
    if any(None in r or any(value is None for value in r.values()) for r in rows):
        raise ValueError('malformed GA gate row')
    if any(not r['GA_requirement'].strip() for r in rows):
        raise ValueError('missing GA acceptance requirement')
    open_gates = [r for r in rows if r['execution_status'] != 'VERIFIED']
    return {'verified': len(rows) - len(open_gates), 'total': len(rows), 'open': [r['area'] for r in open_gates],
            'note': 'Validation evidence only. The source version is set by code completion.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('command', choices=('snapshot', 'seal', 'check', 'status', 'check-vss-runtime'))
    p.add_argument('--evidence', type=Path)
    p.add_argument('--roundtrip', type=Path)
    p.add_argument('--failure-cleanup', type=Path)
    p.add_argument('--caller-access', type=Path)
    p.add_argument('--caller-denial', type=Path)
    args = p.parse_args()
    try:
        if args.command == 'status':
            print(json.dumps(readiness(ROOT), indent=2)); return 0
        if args.evidence is None or not args.evidence.is_dir():
            raise ValueError('existing --evidence directory required')
        if args.command == 'check-vss-runtime':
            if not args.roundtrip or not args.failure_cleanup:
                raise ValueError('VSS runtime verification requires --roundtrip and --failure-cleanup')
            check_vss_runtime(ROOT, args.evidence, args.roundtrip, args.failure_cleanup,
                              args.caller_access, args.caller_denial)
            print(json.dumps({'vss_lab_evidence': 'READY_FOR_REVIEW', 'ga': readiness(ROOT)}, indent=2))
            return 0
        if args.command == 'snapshot':
            write(args.evidence / 'source-before.json', source_manifest(ROOT)); return 0
        if args.command == 'seal':
            seal(ROOT, args.evidence); return 0
        errors = check(ROOT, args.evidence)
        print(json.dumps({'automation_evidence': 'BLOCKED' if errors else 'READY_FOR_REVIEW', 'errors': errors, 'ga': readiness(ROOT)}, indent=2))
        return 1 if errors else 0
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as e:
        print(f'Evidence blocked: {e}', file=sys.stderr); return 1


if __name__ == '__main__':
    sys.exit(main())
