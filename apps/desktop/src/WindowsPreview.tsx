import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
type Shared={busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(value:string)=>void};
type Auth={path:string;secret:string;recovery:boolean};
type Comparison={id:string;label:string;source:number|null;destination:number|null;writable:boolean;unavailable_reason?:string;status:'unchanged'|'different'|'destination_missing'|'destination_unavailable'|'source_unavailable'};
type Backup={generation:{id:string}};
type Plan={generation:string;approval:string;changes:{id:string;label:string;before:number;after:number}[]};
type ApplyResult={checkpoint:string;status:'applied'|'no_changes'|'rolled_back'|'recovery_required';detail:string};
export function Preferences({mode,auth,id,busy,execute,setStatus}:Shared&{mode:'backup'|'restore';auth:Auth;id:string}){
 const [rows,setRows]=useState<Comparison[]>([]),[agree,setAgree]=useState(false),[ids,setIds]=useState<string[]>([]),[plan,setPlan]=useState<Plan|null>(null),[result,setResult]=useState<ApplyResult|null>(null);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy;
 function reset(){setPlan(null);setAgree(false);setResult(null);}
 return <section className="probe"><h2>Windows preferences</h2><p>Capture current-user settings and restore eligible choices after reviewing destination values. Some shell changes take effect after sign-out.</p><WindowsSettingsCoverage auth={auth} id={mode==='restore'?id:''} busy={busy} execute={execute} setStatus={setStatus}/>{mode==='backup'?<><label className="check"><input type="checkbox" checked={agree} disabled={busy} onChange={e=>setAgree(e.target.checked)}/> I approve capturing the current user's supported preferences.</label><button className="primary" disabled={!ready||!agree} onClick={()=>{setAgree(false);void execute('Capturing preferences',async()=>{const r=await invoke<Backup>('capture_preferences',auth);setStatus('Encrypted preferences generation saved: '+r.generation.id.slice(0,8));});}}>Back up Windows preferences</button></>:<><p>Choose a standalone preferences generation above. Compare first; nothing changes until you approve a separate preview.</p><button disabled={!ready||!id} onClick={()=>execute('Comparing preferences',async()=>{setRows([]);setIds([]);reset();const result=await invoke<Comparison[]>('compare_preferences',{...auth,id});setRows(result);setStatus('Read-only preference comparison completed. No changes applied.');})}>Compare Windows preferences</button>{rows.length>0&&<><div className="table-scroll"><table><thead><tr><th>Restore?</th><th>Preference</th><th>Backup</th><th>Current</th><th>Status</th></tr></thead><tbody>{rows.map(r=><tr key={r.id}><td>{r.writable&&r.status==='different'?<input type="checkbox" aria-label={'Select '+r.label} checked={ids.includes(r.id)} disabled={busy} onChange={e=>{setIds(old=>e.target.checked?[...old,r.id]:old.filter(x=>x!==r.id));reset();}}/>:'—'}</td><td>{r.label}</td><td>{valueLabel(r.id,r.source)}</td><td>{valueLabel(r.id,r.destination)}</td><td>{r.unavailable_reason??r.status.replaceAll('_',' ')}</td></tr>)}</tbody></table></div><p>Only existing, valid, changed allowlisted numeric values are eligible. No new registry keys or values are created. Noncanonical numeric strings and populated policy branches block writes.</p><button disabled={!ready||!id||!ids.length} onClick={()=>execute('Previewing preferences',async()=>{reset();setPlan(await invoke<Plan>('preview_preferences',{...auth,id,ids}));setStatus('Review the exact preference changes. No changes applied.');})}>Preview preference restoration</button></>}{plan&&<><h3>Approved changes preview</h3><ul>{plan.changes.map(c=><li key={c.id}>{c.label}: {valueLabel(c.id,c.before)} → {valueLabel(c.id,c.after)}</li>)}</ul><p>Migrasoft saves the approved changes and original values in an encrypted checkpoint before writing. Close Settings and avoid concurrent changes. Sign-out may be required.</p><label className="check"><input type="checkbox" checked={agree} disabled={busy} onChange={e=>setAgree(e.target.checked)}/> I approve these exact current-user registry changes on a disposable test PC.</label><button className="primary" disabled={!ready||!agree} onClick={()=>{const approval=plan.approval;setAgree(false);setPlan(null);void execute('Applying preferences',async()=>{const outcome=await invoke<ApplyResult>('apply_preferences',{...auth,id,ids,approval});setResult(outcome);setRows([]);setIds([]);setStatus(outcome.status.replaceAll('_',' ')+': '+outcome.detail);});}}>Apply approved preferences</button></>}{result&&<div className="recovery"><strong>Preference checkpoint</strong><p>{result.checkpoint}</p><p>{result.status.replaceAll('_',' ')}: {result.detail}</p><p>Review this checkpoint below to recover eligible previous values.</p></div>}<PreferenceRecovery key={auth.path+"|"+(result?.checkpoint??"")} auth={auth} initialCheckpoint={result?.checkpoint??""} busy={busy} execute={execute} setStatus={setStatus}/></>}</section>;
}
type CheckpointSummary = {id: string; timestamp: number};
type RecoveryRow = {
  change: {id: string; label: string; before: number; after: number};
  current: number | null;
  state: 'at_original_value' | 'can_restore' | 'conflict' | 'unavailable';
};
type RecoveryPlan = {checkpoint: string; changes: RecoveryRow[]; approval: string};
const recoveryStatus: Record<RecoveryRow['state'], string> = {
  at_original_value: 'Already at original value',
  can_restore: 'Eligible to recover',
  conflict: 'Changed elsewhere',
  unavailable: 'Unavailable',
};

function PreferenceRecovery({auth, initialCheckpoint, busy, execute, setStatus}: Shared & {
  auth: Auth; initialCheckpoint: string;
}) {
  const [checkpoint, setCheckpoint] = useState(initialCheckpoint);
  const [checkpoints, setCheckpoints] = useState<CheckpointSummary[] | null>(null);
  const [preview, setPreview] = useState<RecoveryPlan | null>(null);
  const [approved, setApproved] = useState(false);
  const ready = !!auth.path.trim() && !!auth.secret && !busy;
  const eligible = preview?.changes.filter(row => row.state === 'can_restore').length ?? 0;
  function resetPreview() {
    setPreview(null);
    setApproved(false);
  }
  function select(id: string) {
    setCheckpoint(id);
    resetPreview();
  }
  return <div className="subpanel">
    <h3>Recover Windows preferences</h3>
    <p>Review a checkpoint on the original Windows profile to restore previous values. Settings with conflicting or unavailable values are left in place.</p>
    <button disabled={!ready} onClick={() => execute('Finding preference checkpoints', async () => {
      setCheckpoints(null);
      const rows = await invoke<CheckpointSummary[]>('list_preference_checkpoints', auth);
      setCheckpoints(rows);
      setStatus(rows.length ? 'Preference checkpoints loaded. Re-enter the repository secret to preview.' : 'No active preference recovery checkpoints found.');
    })}>Find preference checkpoints</button>
    {checkpoints && checkpoints.length > 0 && <label>Saved preference checkpoints
      <select value={checkpoint} disabled={busy} onChange={event => select(event.target.value)}>
        <option value="">Choose a checkpoint</option>
        {checkpoints.map(row => <option key={row.id} value={row.id}>{new Date(row.timestamp * 1000).toLocaleString()} · {row.id}</option>)}
      </select>
    </label>}
    <label>Preference checkpoint ID<input value={checkpoint} disabled={busy} onChange={event => select(event.target.value)} /></label>
    <button disabled={!ready || !/^[0-9a-f]{32}$/.test(checkpoint)} onClick={() => execute('Checking preference recovery', async () => {
      resetPreview();
      setPreview(await invoke<RecoveryPlan>('preview_preference_recovery', {...auth, checkpoint}));
      setStatus('Review recovery observations. Re-enter the repository secret to apply eligible values.');
    })}>Preview preference recovery</button>
    {preview && <>
      <div className="table-scroll"><table>
        <thead><tr><th>Preference</th><th>Original</th><th>Attempted</th><th>Current</th><th>Recovery</th></tr></thead>
        <tbody>{preview.changes.map(({change, current, state}) => <tr key={change.id}>
          <td>{change.label}</td><td>{valueLabel(change.id,change.before)}</td><td>{valueLabel(change.id,change.after)}</td><td>{valueLabel(change.id,current)}</td><td>{recoveryStatus[state]}</td>
        </tr>)}</tbody>
      </table></div>
      <p>Check the values carefully. An attempted value can also be set by another application.</p>
      <label className="check"><input type="checkbox" checked={approved} disabled={!eligible || busy} onChange={event => setApproved(event.target.checked)} /> I approve restoring the eligible original values shown above.</label>
      <button className="primary" disabled={!ready || !eligible || !approved} onClick={() => execute('Recovering preferences', async () => {
        resetPreview();
        const result = await invoke<ApplyResult>('execute_preference_recovery', {
          ...auth, checkpoint: preview.checkpoint, approval: preview.approval, confirmed: true,
        });
        setStatus(result.detail);
      })}>Recover approved preference values</button>
    </>}
  </div>;
}

type Metadata={directory:boolean;bytes:number;attributes:Record<string,boolean>;creation_filetime:string;modified_filetime:string;accessed_filetime:string;special_capture_required:boolean;native?:{volume_serial:string;file_index:string;links:number;filesystem:string;local_volume_guid:string;supports_compression:boolean;supports_sparse_files:boolean;streams:{name:string;size:string;allocated:string}[];security_sddl:string|null;security_warning:string|null}|null;native_warning?:string|null};
export function MetadataProbe({busy,execute,setStatus}:Shared){
 const [path,setPath]=useState(''),[report,setReport]=useState<Metadata|null>(null);
 return <section className="probe"><h2>Filesystem metadata inspection</h2><p>Inspect one trusted local entry without reading its content. Ordinary folder backups preserve creation and last-write times, selected attributes and bounded named file streams. Native link identities, stream names and owner/group/DACL descriptors are inspected when available; ACLs are not applied.</p><label>Absolute local entry path<input value={path} disabled={busy} onChange={e=>{setPath(e.target.value);setReport(null);}} placeholder="C:\TestData\example.txt"/></label><button disabled={busy||!path.trim()} onClick={()=>execute('Inspecting metadata',async()=>{setReport(null);setReport(await invoke<Metadata>('inspect_metadata',{path}));setStatus('Read-only filesystem inspection completed.');})}>Inspect filesystem entry</button>{report&&<><p>{report.directory?'Directory':'File'} · {report.bytes.toLocaleString()} bytes</p><p>Attributes: {Object.entries(report.attributes).filter(([,v])=>v).map(([k])=>k.replaceAll('_',' ')).join(', ')||'none of the inspected flags'}</p><p>Special capture required: {report.special_capture_required?'Yes':'Not indicated by inspected attributes'}</p><dl><dt>Created (Windows FILETIME)</dt><dd>{report.creation_filetime}</dd><dt>Modified (Windows FILETIME)</dt><dd>{report.modified_filetime}</dd><dt>Accessed (Windows FILETIME)</dt><dd>{report.accessed_filetime}</dd></dl>{report.native_warning&&<p role="status">{report.native_warning}</p>}{report.native&&<><h3>Native file identity</h3><dl><dt>Volume serial</dt><dd>{report.native.volume_serial}</dd><dt>File system</dt><dd>{report.native.filesystem}</dd><dt>Volume GUID</dt><dd>{report.native.local_volume_guid}</dd><dt>Compression support</dt><dd>{report.native.supports_compression?'Yes':'No'}</dd><dt>Sparse file support</dt><dd>{report.native.supports_sparse_files?'Yes':'No'}</dd><dt>File index</dt><dd>{report.native.file_index}</dd><dt>Hard links</dt><dd>{report.native.links}</dd></dl><h3>Data streams</h3><div className="table-scroll"><table><thead><tr><th>Name</th><th>Bytes</th><th>Allocated bytes</th></tr></thead><tbody>{report.native.streams.map(s=><tr key={s.name}><td>{s.name}</td><td>{s.size}</td><td>{s.allocated}</td></tr>)}</tbody></table></div>{report.native.security_warning&&<p>{report.native.security_warning}</p>}{report.native.security_sddl&&<details><summary>Owner, group and DACL (local inspection)</summary><p style={{overflowWrap:'anywhere'}}>{report.native.security_sddl}</p></details>}</>}</>}</section>;
}

type TokenReport={elevated:boolean;elevation_type:string;session_id:number;privileges:{name:string;present:boolean;enabled:boolean}[]};
export function PrivilegeProbe({busy,execute,setStatus}:Shared){
 const [report,setReport]=useState<TokenReport|null>(null);
 return <section className="probe"><h2>Windows privilege preflight</h2><p>Inspect the current process token only. This does not request elevation or enable privileges.</p><button disabled={busy} onClick={()=>execute('Inspecting process token',async()=>{setReport(null);setReport(await invoke<TokenReport>('privilege_preflight'));setStatus('Read-only token inspection completed.');})}>Inspect process privileges</button>{report&&<><p>{report.elevated?'Elevated process — reopen normally for ordinary desktop use.':'Process not elevated.'} Token type: {report.elevation_type}; session: {report.session_id}.</p><div className="table-scroll"><table><thead><tr><th>Privilege</th><th>Present</th><th>Enabled</th></tr></thead><tbody>{report.privileges.map(p=><tr key={p.name}><td>{p.name}</td><td>{p.present?'Yes':'No'}</td><td>{p.enabled?'Yes':'No'}</td></tr>)}</tbody></table></div><p>Presence is not permission to perform a backup or restoration. Privileged migration operations remain unavailable.</p></>}</section>;
}

type JournalPreview = {drive: string; serial: string; volume: string; approval: string};
type JournalResult = {journal_id: string; first: string; next: string; lowest_valid: string; maximum_size: string};

export function JournalStatus({busy,execute,setStatus}:Shared) {
  const [drive,setDrive]=useState('');
  const [preview,setPreview]=useState<JournalPreview|null>(null);
  const [confirmed,setConfirmed]=useState(false);
  const [result,setResult]=useState<JournalResult|null>(null);
  function reset() { setPreview(null);setConfirmed(false);setResult(null); }
  return <section className="probe">
    <h3>NTFS change-journal status</h3>
    <p>Inspect the change journal on a fixed local NTFS volume. Windows requests elevation, then shows the exact volume for approval.</p>
    <label>NTFS drive letter<input value={drive} disabled={busy} maxLength={1} onChange={event=>{setDrive(event.target.value.toUpperCase());reset();}} placeholder="C"/></label>
    <button disabled={busy||!/^[A-Z]$/.test(drive)} onClick={()=>execute('Reviewing the selected NTFS volume',async()=>{
      reset();
      setPreview(await invoke<JournalPreview>('preview_journal_status',{drive}));
      setStatus('Review the volume identity before requesting elevation.');
    })}>Preview journal volume</button>
    {preview&&<>
      <p>Drive {preview.drive}: · Serial {preview.serial} · {preview.volume}</p>
      <label className="check"><input type="checkbox" checked={confirmed} disabled={busy} onChange={event=>setConfirmed(event.target.checked)}/> I approve reading journal status on this volume.</label>
      <button disabled={busy||!confirmed} onClick={()=>execute('Reading approved journal status',async()=>{
        setConfirmed(false);
        setResult(null);
        const response=await invoke<JournalResult|null>('query_journal_status',{drive,approval:preview.approval,confirmed:true});
        setResult(response);
        setStatus(response?'NTFS change-journal status read.':'Journal status request declined.');
      })}>Read approved journal status</button>
    </>}
    {result&&<dl><dt>Journal ID</dt><dd>{result.journal_id}</dd><dt>First retained USN</dt><dd>{result.first}</dd><dt>Next USN</dt><dd>{result.next}</dd><dt>Lowest valid USN</dt><dd>{result.lowest_valid}</dd><dt>Configured maximum size</dt><dd>{result.maximum_size} bytes</dd></dl>}
  </section>;
}

export function BrokerLab({busy,execute,setStatus}:Shared){
 const [enabled,setEnabled]=useState<boolean|null>(null),[approved,setApproved]=useState(false),[result,setResult]=useState<{worker_pid:number;session_id:number}|null>(null);
 return <section className="probe"><h2>Temporary elevated worker — laboratory only</h2><p>Read-only UAC handshake. No backup, restore or privilege changes are authorized. Use only a disposable VM and a trusted executable directory.</p><button disabled={busy} onClick={()=>execute('Checking lab build',async()=>{setApproved(false);setResult(null);setEnabled(await invoke<boolean>('broker_lab_available'));setStatus('Lab availability checked.');})}>Check broker lab availability</button>{enabled===false&&<p>Disabled in normal builds.</p>}{enabled===true&&<><label className="check"><input type="checkbox" checked={approved} disabled={busy} onChange={e=>setApproved(e.target.checked)}/> I authorize the read-only UAC test in a disposable VM.</label><button disabled={busy||!approved} onClick={()=>{setApproved(false);setResult(null);void execute('Requesting UAC diagnostic',async()=>{setResult(await invoke<{worker_pid:number;session_id:number}>('broker_lab_diagnostic',{approved:true}));setStatus('Diagnostic handshake and worker exit observed.');});}}>Run elevated diagnostic</button></>}{result&&<p>Worker PID {result.worker_pid}; Windows session {result.session_id}. No migration authorization granted.</p>}</section>;
}

type SnapshotLocation={path:string;volume:string;relative:string;filesystem:string;serial:number;file_index:string;drive_type:number};
type SnapshotPreview={source:SnapshotLocation;destination:SnapshotLocation;candidate:boolean;note:string};
export function SnapshotPreflight({busy,execute,setStatus}:Shared){
 const [source,setSource]=useState(''),[destination,setDestination]=useState(''),[report,setReport]=useState<SnapshotPreview|null>(null);
 return <section className="probe"><h2>Snapshot volume preflight — read-only</h2><p>Inspect two existing, ordinary local directories. This checks an initial fixed NTFS source and separate local NTFS destination candidate; it does not create a snapshot, authorize elevation or check writer consistency.</p><label>Snapshot source directory<input value={source} disabled={busy} onChange={e=>{setSource(e.target.value);setReport(null);}} placeholder="C:\TestData"/></label><label>Snapshot destination directory<input value={destination} disabled={busy} onChange={e=>{setDestination(e.target.value);setReport(null);}} placeholder="E:\FixtureRepo"/></label><button disabled={busy||!source.trim()||!destination.trim()} onClick={()=>execute('Inspecting snapshot volume candidates',async()=>{setReport(null);setReport(await invoke<SnapshotPreview>('snapshot_preflight',{source,destination}));setStatus('Read-only volume inspection completed. No snapshot created.');})}>Inspect snapshot volumes</button>{report&&<><p>{report.candidate?'Candidate volume layout':'Not a candidate for this initial layout'}</p><p>{report.note}</p><dl>{([['Source',report.source],['Destination',report.destination]] as const).map(([label,item])=><React.Fragment key={label}><dt>{label}</dt><dd style={{overflowWrap:'anywhere'}}>{item.path}</dd><dt>{label} volume</dt><dd style={{overflowWrap:'anywhere'}}>{item.volume} · {item.filesystem}</dd><dt>{label} volume-relative path</dt><dd>{item.relative}</dd><dt>{label} directory identity</dt><dd>{item.serial} / {item.file_index}</dd></React.Fragment>)}</dl></>}</section>;
}

type FolderSnapshotPreview={locations:SnapshotPreview;sources:SnapshotLocation[];components:boolean;approval:string};

export function FolderSnapshot({auth,source,busy,execute,setStatus}:Shared&{auth:Auth;source:string}) {
  const [additional,setAdditional] = useState('');
  const [components,setComponents] = useState(false);
  const [preview,setPreview] = useState<FolderSnapshotPreview|null>(null);
  const [confirmed,setConfirmed] = useState(false);
  const sources = [source.trim(), ...additional.split(/\r?\n/).map(path=>path.trim()).filter(Boolean)];
  const ready = !busy && !!auth.path.trim() && !!auth.secret && !!source.trim() && sources.length <= 8;
  function reset() {
    setPreview(null);
    setConfirmed(false);
  }
  return <section className="probe">
    <h2>VSS folder backup</h2>
    <p>Capture up to eight folders on fixed local NTFS drives in one Windows shadow-copy set. Use an existing encrypted repository on a separate local NTFS volume.</p>
    <label>Additional VSS source folders, one per line<textarea disabled={busy} value={additional} onChange={event=>{setAdditional(event.target.value);reset();}}/></label>
    {sources.length>8&&<p role="alert">Use up to eight source folders, including the primary folder above.</p>}
    <label className="check"><input type="checkbox" checked={components} disabled={busy} onChange={event=>{setComponents(event.target.checked);reset();}}/> Include eligible VSS writer components fully covered by these folders</label>
    <button disabled={!ready} onClick={()=>execute('Reviewing VSS folder backup',async()=>{
      reset();
      setPreview(await invoke<FolderSnapshotPreview>('preview_folder_snapshot',{...auth,sources,components}));
      setStatus('Review the sources and repository. Re-enter the repository secret to start the approved backup.');
    })}>Preview VSS backup</button>
    {preview&&<>
      <dl>
        {preview.sources.map((item,index)=><React.Fragment key={item.path}>
          <dt>{preview.sources.length===1&&!preview.components?'Source folder':`Source-${index+1}`}</dt><dd>{item.path}</dd>
          <dt>Source volume</dt><dd>{item.volume}</dd>
        </React.Fragment>)}
        <dt>Encrypted repository</dt><dd>{preview.locations.destination.path}</dd>
        <dt>Repository volume</dt><dd>{preview.locations.destination.volume}</dd>
      </dl>
      {preview.components&&<p>Windows will ask you to approve the eligible writer components it finds.</p>}
      <label className="check"><input type="checkbox" checked={confirmed} disabled={busy} onChange={event=>setConfirmed(event.target.checked)}/> I approve a VSS backup of these folders to this repository.</label>
      <button className="primary" disabled={!ready||!confirmed} onClick={()=>execute('Backing up the approved VSS folders',async()=>{
        reset();
        const result=await invoke<Backup|null>('create_folder_snapshot',{...auth,sources,components,approval:preview.approval,confirmed:true});
        setStatus(result?'VSS folder backup saved. Generation '+result.generation.id:'VSS folder backup declined.');
      })}>Start approved VSS backup</button>
    </>}
  </section>;
}

type SettingsDisposition = 'restorable'|'capture_only'|'manual'|'other_workflow'|'excluded';
type SettingsApplicability = 'available'|'hardware_unavailable'|'needs_review'|'unsupported_build'|'unavailable'|'policy_or_profile';
type CoverageRow = {
  id:string;label:string;location:string;disposition:SettingsDisposition;
  applicability:SettingsApplicability;action:string;setting_id:string|null;archived_value:number|null;local_value:number|null;
};
type Coverage = {
  build:number|null;archive_schema:number|null;captured_rules:number;writable_rules:number;rows:CoverageRow[];
};

const dispositionLabels: Record<SettingsDisposition,string> = {
  restorable:'Restore with Migrasoft',capture_only:'Capture for review',manual:'Set in Windows',
  other_workflow:'Use the indicated workflow',excluded:'Review locally',
};
const applicabilityLabels: Record<SettingsApplicability,string> = {
  available:'Available',hardware_unavailable:'Required device unavailable',needs_review:'Review on this PC',
  unsupported_build:'Windows build unavailable or unsupported',unavailable:'Setting unavailable',
  policy_or_profile:'Blocked by build, policy, or profile',
};

function valueLabel(id:string|null,value:number|null) {
  if(value===null)return '—';
  if(id==='mouse.wheel_lines'&&value===4294967295)return 'One page';
  if(id?.startsWith('keys.'))return value?'On':'Off';
  if(id==='touch.feedback')return value===0?'Off':value===2?'Presentation indicator':'On';
  return String(value);
}

function WindowsSettingsCoverage({auth,id,busy,execute,setStatus}:Shared&{auth:Auth;id:string}) {
  const [report,setReport]=useState<Coverage|null>(null);
  const [location,setLocation]=useState('');
  const [disposition,setDisposition]=useState<SettingsDisposition|''>('');
  const [search,setSearch]=useState('');
  const [page,setPage]=useState(0);
  const pageSize=20;
  const needle=search.trim().toLowerCase();
  const results=report?.rows.filter(row=>(!location||row.location===location)&&
    (!disposition||row.disposition===disposition)&&
    (!needle||[row.label,row.location,row.id].some(value=>value.toLowerCase().includes(needle))))??[];
  const locations=[...new Set(report?.rows.map(row=>row.location)??[])].sort();
  function open(fromBackup:boolean) {
    return execute('Reviewing Windows settings coverage',async()=>{
      setReport(null);
      setPage(0);
      setLocation('');
      setDisposition('');
      setSearch('');
      setReport(await invoke<Coverage>('review_windows_settings',fromBackup?{...auth,id}:{path:'',secret:'',recovery:false,id:null}));
      setStatus('Windows settings coverage reviewed.');
    });
  }
  return <div className="subpanel">
    <h3>Windows Backup settings coverage</h3>
    <button disabled={busy} onClick={()=>open(false)}>Inspect settings on this PC</button>
    {!!id&&<button disabled={busy||!auth.secret||!auth.path.trim()} onClick={()=>open(true)}>Review settings coverage with selected backup</button>}
    {report&&<>
      <p>{report.rows.length} catalog items · {report.captured_rules} capturable preferences · {report.writable_rules} restorable where supported.</p>
      <p>{report.build?'Windows build '+report.build:'Windows build unavailable'}{report.archive_schema?' · Archive settings schema '+report.archive_schema:''}</p>
      <label>Find a Windows setting<input value={search} onChange={event=>{setSearch(event.target.value);setPage(0);}} disabled={busy}/></label>
      <label>Windows settings location<select value={location} onChange={event=>{setLocation(event.target.value);setPage(0);}} disabled={busy}>
        <option value="">All locations</option>
        {locations.map(item=><option key={item}>{item}</option>)}
      </select></label>
      <label>Migration option<select value={disposition} onChange={event=>{setDisposition(event.target.value as SettingsDisposition|'');setPage(0);}} disabled={busy}>
        <option value="">All options</option>
        {(Object.entries(dispositionLabels) as [SettingsDisposition,string][]).map(([key,label])=><option key={key} value={key}>{label}</option>)}
      </select></label>
      {results.length>0?<>
        <div className="table-scroll"><table>
          <thead><tr><th>Setting and location</th><th>Migration option</th><th>Destination</th>{report.archive_schema&&<th>Backup</th>}</tr></thead>
          <tbody>{results.slice(page*pageSize,(page+1)*pageSize).map(row=><tr key={row.id}>
            <th scope="row">{row.label}<br/><small>{row.location}</small></th>
            <td>{dispositionLabels[row.disposition]}<br/><small>{row.action}</small></td>
            <td>{applicabilityLabels[row.applicability]}{row.local_value!==null&&<><br/>{valueLabel(row.setting_id,row.local_value)}</>}</td>
            {report.archive_schema&&<td>{valueLabel(row.setting_id,row.archived_value)}</td>}
          </tr>)}</tbody>
        </table></div>
        <p>{page*pageSize+1}–{Math.min((page+1)*pageSize,results.length)} of {results.length} settings</p>
        <button disabled={busy||page===0} onClick={()=>setPage(page-1)}>Previous settings</button>
        <button disabled={busy||(page+1)*pageSize>=results.length} onClick={()=>setPage(page+1)}>Next settings</button>
      </>:<p>No settings match this filter.</p>}
    </>}
  </div>;
}
