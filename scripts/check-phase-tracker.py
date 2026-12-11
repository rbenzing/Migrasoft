"""Check package versions and recorded source completion."""
import pathlib, re, tomllib, json
root = pathlib.Path(__file__).resolve().parents[1]
version = tomllib.loads((root/'Cargo.toml').read_text())['workspace']['package']['version']
tracker = (root/'docs/PHASE-TRACKER.md').read_text()
assert re.search(r'^Baseline: '+re.escape(version)+r' \| Updated: \d{4}-\d{2}-\d{2} \| Code completion:', tracker, re.M), 'Tracker version/date missing or stale'
assert version in (root/'CHANGELOG.md').read_text(), 'Changelog version missing'
for name in ['apps/desktop/package.json','apps/desktop/src-tauri/tauri.conf.json']:
    assert json.loads((root/name).read_text())['version']==version, f'Version mismatch: {name}'
assert tomllib.loads((root/'apps/desktop/src-tauri/Cargo.toml').read_text())['package']['version']==version, 'Tauri crate version mismatch'
assert f'v{version}</span>' in (root/'apps/desktop/src/main.tsx').read_text(), 'Visible desktop version mismatch'
assert re.fullmatch(r'0\.(?:[1-9]|10)\.\d+|0\.0\.[1-3]|1\.0\.0(?:-(?:alpha|beta|rc)\.\d+|-alpha|-beta)?',version), 'Use roadmap development versions; reserve prerelease labels for 1.0.0'
statuses = {'Implemented','Partial','Not implemented'}
phases = re.search(r'## Phase matrix\n(.*?)\n## Feature-level tracking',tracker,re.S).group(1)
expected = ['0.0.1','0.0.2','0.0.3','0.1.0','0.2.0','0.3.0','0.4.0','0.5.0','0.6.0','0.7.0','0.8.0','0.9.0','0.10.0','1.0.0-alpha','1.0.0-beta','1.0.0-rc.1','1.0.0']
rows = [r.strip('|').split('|') for r in phases.splitlines() if re.match(r'^\| \d',r)]
assert [r[0].strip().split()[0] for r in rows] == expected, 'Phase list incomplete or unordered'
assert all(len(r)==4 and r[1].strip() in statuses and all(x.strip() for x in r) for r in rows), 'Invalid phase row'
features=tracker.split('## Feature-level tracking',1)[1].split('## Iteration policy',1)[0]
feature_rows=[r.strip('|').split('|') for r in features.splitlines() if r.startswith('| ') and not r.startswith('| Feature |')]
assert len(feature_rows)>=20 and all(len(r)==3 and r[1].strip() in statuses and r[2].strip() for r in feature_rows), 'Invalid feature status'
incomplete = [r[0].strip() for r in feature_rows if r[1].strip() != 'Implemented']
completion = 'INCOMPLETE' if incomplete else 'COMPLETE'
assert f'| Code completion: **{completion}**' in tracker, 'Code completion header differs from feature statuses'
if version.startswith('1.0.0'):
    assert not incomplete, '1.0.0 source is incomplete: ' + ', '.join(incomplete)
print(f'{version}: {len(rows)} roadmap phases, {len(feature_rows)} code features, '
      f'{len(incomplete)} incomplete; tracker structure OK.')
