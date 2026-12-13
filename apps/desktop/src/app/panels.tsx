import React from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Selective } from '../Selective';
import type { Audit, Ctx, IncrementalReport, Inventory, Report, Summary, System } from './types';

/** Connect to a repository. The password is kept in memory for the session and is cleared by Lock or by idling. */
export function RepositoryConnect(c: Ctx) {
  return (
    <section className="probe">
      <h2>Open an encrypted repository</h2>
      <label>Absolute repository folder path
        <input value={c.path} disabled={c.busy} onChange={e => c.updatePath(e.target.value)} placeholder="E:\MigrasoftBackup" />
      </label>
      <label>{c.recovery ? 'Recovery key (hex)' : 'Repository password'}
        <input type="password" autoComplete="off" value={c.secret} disabled={c.busy} onChange={e => c.setSecret(e.target.value)} />
      </label>
      <label className="check">
        <input type="checkbox" checked={c.recovery} disabled={c.busy} onChange={e => c.setRecovery(e.target.checked)} /> Unlock with offline recovery key
      </label>
      <p className="hint">The password stays in memory while this repository is unlocked and is cleared when you lock it or after 10 minutes without activity. It is never written to disk.</p>
      <button className="primary" disabled={!c.ready} onClick={() => c.execute('Opening repository', async () => {
        c.setGenerations([]); c.setId(''); c.setConfirmed(false);
        const rows = await invoke<Summary[]>('list_generations', c.auth);
        c.setGenerations(rows);
        c.setStatus(`Repository unlocked. ${rows.length} authenticated generation manifests found.`);
      })}>Unlock repository</button>
    </section>
  );
}

export function RepositoryCreate(c: Ctx) {
  return (
    <section className="probe">
      <h2>Create a repository (first use only)</h2>
      <p>The repository folder must not exist. Use a strong unique password of at least 12 characters.</p>
      <label className="check">
        <input type="checkbox" checked={c.createRecovery} disabled={c.busy} onChange={e => c.setCreateRecovery(e.target.checked)} /> Generate offline recovery key
      </label>
      <button className="primary" disabled={!c.ready || c.recovery || c.secret.length < 12 || !!c.token} onClick={() => c.execute('Creating repository', async () => {
        const r = await invoke<{ recovery_key: string | null }>('create_repository', { path: c.path, password: c.secret, recovery: c.createRecovery });
        c.setToken(r.recovery_key ?? '');
        c.setStatus('Repository created and unlocked.');
      })}>Create encrypted repository</button>
      {c.token && (
        <div className="recovery">
          <strong>Save this recovery key now</strong>
          <p className="key">{c.token}</p>
          <button onClick={() => c.setToken('')}>I saved the key — hide it</button>
        </div>
      )}
    </section>
  );
}

export function BackupFolder(c: Ctx) {
  const incrementalReady = c.ready && !!c.source.trim() && !c.token && (c.baseline === '' || /^[0-9a-f]{32}$/.test(c.baseline));
  return (
    <section className="probe">
      <h2>Back up a folder</h2>
      <label>Absolute source folder path
        <input value={c.source} disabled={c.busy} onChange={e => c.setSource(e.target.value)} placeholder="C:\TestData" />
      </label>
      <p className="hint">Each scan creates a new generation, reuses verified identical chunks, and compresses new chunks when beneficial. Unsupported metadata, reparse points and unavailable files stop the backup.</p>
      <button className="primary" disabled={!c.ready || !c.source.trim() || !!c.token} onClick={() => c.execute('Backing up', async () => {
        const r = await invoke<Report>('backup_folder', { ...c.auth, source: c.source });
        c.setStatus(`Backup committed: ${c.format(r.generation)}. ${r.new_chunks} new chunks; ${r.reused_chunks} reused.`);
      })}>Create backup generation</button>
      <h3>NTFS incremental backup</h3>
      <p>Leave the baseline blank to create one. Reuse an earlier generation from this folder when its NTFS journal evidence is still valid.</p>
      <label>Baseline generation ID
        <input value={c.baseline} disabled={c.busy} onChange={e => c.setBaseline(e.target.value.trim())} />
      </label>
      <button className="primary" disabled={!incrementalReady} onClick={() => c.execute('Backing up with NTFS change tracking', async () => {
        const report = await invoke<IncrementalReport>('backup_folder_incremental', { ...c.auth, source: c.source, baseline: c.baseline || null });
        c.setBaseline(report.backup.generation.id);
        const detail = report.files_reused_without_read > 0
          ? `${report.files_reused_without_read} unchanged ${report.files_reused_without_read === 1 ? 'file' : 'files'} reused without reading source contents.`
          : report.journal_available ? 'All file contents scanned.' : 'Journal evidence unavailable. The ordinary scan completed.';
        c.setStatus(`Backup committed: ${c.format(report.backup.generation)}. ${detail}`);
      })}>Create NTFS incremental backup</button>
    </section>
  );
}

/** Pick the generation that the tabs below act on. */
export function GenerationBar(c: Ctx) {
  return (
    <div className="generation-bar">
      <button disabled={!c.ready} onClick={() => c.execute('Loading generations', async () => {
        c.setGenerations([]); c.setId(''); c.setConfirmed(false);
        const rows = await invoke<Summary[]>('list_generations', c.auth);
        c.setGenerations(rows);
        c.setStatus(`${rows.length} authenticated generation manifests found. Verify to check every content object.`);
      })}>List generations</button>
      <label>Choose generation
        <select value={c.id} disabled={c.busy} onChange={e => { c.setId(e.target.value); c.setConfirmed(false); }}>
          <option value="">Select a generation</option>
          {c.generations.map(g => <option key={g.id} value={g.id}>{new Date(g.timestamp * 1000).toLocaleString()} · {c.format(g)} · {g.id.slice(0, 8)}</option>)}
        </select>
      </label>
      <button disabled={!c.ready || !c.id} onClick={() => c.execute('Verifying', async () => {
        const r = await invoke<Summary>('verify_generation', { ...c.auth, id: c.id });
        c.setStatus('Verified: ' + c.format(r));
      })}>Verify selected generation</button>
    </div>
  );
}

export function RestoreFolder(c: Ctx) {
  return (
    <section className="probe">
      <h2>Restore to a new folder</h2>
      <label>New destination directory (must not exist)
        <input value={c.destination} disabled={c.busy} onChange={e => { c.setDestination(e.target.value); c.setConfirmed(false); }} placeholder="C:\RecoveredData" />
      </label>
      <label className="check">
        <input type="checkbox" disabled={c.busy} checked={c.confirmed} onChange={e => c.setConfirmed(e.target.checked)} /> I confirm this is a trusted destination for restored test files.
      </label>
      <button className="primary" disabled={!c.ready || !c.id || !c.destination.trim() || !c.confirmed} onClick={() => {
        c.setConfirmed(false);
        void c.execute('Restoring', async () => {
          const r = await invoke<Summary>('restore_folder', { ...c.auth, id: c.id, destination: c.destination });
          c.setStatus('Restored and verified: ' + c.format(r));
        });
      }}>Restore selected generation</button>
    </section>
  );
}

export function SelectiveRecovery(c: Ctx) {
  return (
    <section className="probe">
      <Selective key={JSON.stringify(['Selective', c.path, c.id])} auth={c.auth} id={c.id} busy={c.busy} execute={c.execute} setStatus={c.setStatus} />
    </section>
  );
}

export function PortableArchive(c: Ctx) {
  return (
    <section className="probe">
      <h2>Portable archive</h2>
      <label>Absolute .migra file path
        <input value={c.archive} disabled={c.busy} onChange={e => c.setArchive(e.target.value)} placeholder="E:\Backup.migra" />
      </label>
      <p className="hint">Export a selected generation to a new file, or import an existing file into a new repository path above. Imports retain the source password and recovery key. New exports use MA02; older Migrasoft versions cannot read them.</p>
      <div className="tabs">
        <button className="primary" disabled={!c.ready || !c.id || !c.archive.trim()} onClick={() => c.execute('Exporting', async () => {
          const r = await invoke<Summary>('export_archive', { ...c.auth, id: c.id, destination: c.archive });
          c.setStatus('Exported: ' + c.format(r));
        })}>Export generation</button>
        <button className="primary" disabled={!c.ready || !c.archive.trim()} onClick={() => c.execute('Importing', async () => {
          c.setGenerations([]); c.setId('');
          const r = await invoke<Summary>('import_archive', { ...c.auth, archive: c.archive });
          c.setStatus('Imported and verified: ' + c.format(r));
        })}>Import into new repository</button>
      </div>
    </section>
  );
}

export function RepositoryAudit(c: Ctx) {
  return (
    <section className="probe">
      <h2>Repository audit</h2>
      <p className="hint">Verify active and retired generations and preview unreferenced objects for future garbage collection. No objects will be removed.</p>
      <button disabled={!c.ready} onClick={() => c.execute('Auditing repository', async () => {
        const r = await invoke<Audit>('audit_repository', c.auth);
        c.setStatus(`Verified ${r.generations} active and ${r.retired_generations} retired generations, ${r.referenced_objects} referenced objects. Found ${r.orphan_objects} orphan objects (${r.orphan_bytes} bytes), ${r.pending_files} pending files and ${r.unexpected_entries} unexpected entries. Nothing deleted.`);
      })}>Audit repository</button>
    </section>
  );
}

export function SystemInventory(c: Ctx) {
  const { system, inventory } = c;
  return (
    <section className="probe">
      <h2>System and application inventory</h2>
      <button disabled={c.busy} onClick={() => c.execute('Scanning system', async () => {
        const result = await invoke<System>('system_inventory');
        c.setSystem(result);
        c.setStatus('Read-only system discovery completed.');
      })}>Scan Windows and profiles</button>
      {system && (
        <div>
          <p>Windows {system.edition} · {system.display_version} · Build {system.build} · {system.architecture}</p>
          {system.warnings.map((w, i) => <p key={i}>{w}</p>)}
          <h3>Registered profiles</h3>
          <p>Registry paths only; account identity and restore eligibility are not validated.</p>
          <div className="table-scroll"><table><thead><tr><th>Profile path</th><th>SID</th></tr></thead><tbody>
            {system.profiles.map(p => <tr key={p.sid}><td>{p.path}</td><td>{p.sid}</td></tr>)}
          </tbody></table></div>
        </div>
      )}
      <h3 className="spaced">Installed applications</h3>
      <p>Read-only current-user and machine uninstall registry views. Inventory is not application migration; Store apps and unregistered software may be absent.</p>
      <button disabled={c.busy} onClick={() => c.execute('Scanning registry', async () => {
        const result = await invoke<Inventory>('application_inventory');
        c.setInventory(result);
        c.setStatus(`${result.applications.length} registry entries found.`);
      })}>Scan installed applications</button>
      {inventory && (
        <>
          <div>{inventory.warnings.map((w, i) => <p key={i}>{w}</p>)}</div>
          <div className="table-scroll"><table><thead><tr><th>Name</th><th>Version</th><th>Publisher</th><th>Scope / view</th></tr></thead><tbody>
            {inventory.applications.map((a, i) => <tr key={i}><td>{a.name}</td><td>{a.version}</td><td>{a.publisher}</td><td>{a.scope} / {a.view}</td></tr>)}
          </tbody></table></div>
        </>
      )}
    </section>
  );
}
