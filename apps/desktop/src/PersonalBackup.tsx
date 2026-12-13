import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
type Auth={path:string;secret:string;recovery:boolean};
type Folder={id:string;path:string|null;warning:string|null};
type Preview={origin:{source_sid:string;source_profile:string;folders:string[]};folders:{id:string;path:string}[];approval:string};
type Report={generation:{id:string;files:number;directories:number}};
type Props={auth:Auth;busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(s:string)=>void};
export function PersonalBackup({auth,busy,execute,setStatus}:Props){
 const [folders,setFolders]=useState<Folder[]>([]),[ids,setIds]=useState<string[]>([]),[plan,setPlan]=useState<Preview|null>(null),[approved,setApproved]=useState(false);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy;
 function clear(){setPlan(null);setApproved(false);}
 return <section className="probe"><h2>Personal folder backup</h2><p>Find the verified, non-elevated current Windows user's personal folders and back up your selection together. Redirected local locations may be included. Close running applications first. This is not a VSS snapshot or a complete profile backup. Files with unsupported metadata or unavailable cloud content can cause the entire backup to fail.</p>
 <button disabled={busy} onClick={()=>{clear();setFolders([]);setIds([]);void execute('Discovering personal folders',async()=>{const result=await invoke<Folder[]>('discover_personal_folders');setFolders(result);setStatus(`${result.filter(f=>f.path!==null).length} available personal folders. Select the folders to back up.`);});}}>Find my personal folders</button>
 {folders.map(f=><div key={f.id}><label className="check"><input type="checkbox" disabled={busy||!f.path} checked={ids.includes(f.id)} onChange={e=>{clear();setIds(old=>e.target.checked?[...old,f.id]:old.filter(v=>v!==f.id));}}/>{f.id}</label><p className="hint">{f.path??f.warning??'Unavailable'}</p></div>)}
 {folders.length>0&&<button disabled={!ready||ids.length===0} onClick={()=>{clear();void execute('Preparing personal folder backup',async()=>{setPlan(await invoke<Preview>('preview_personal_backup',{...auth,ids}));setStatus('Review the exact folder locations. Re-enter your repository secret to authorize capture.');});}}>Preview selected folders</button>}
 {plan&&<><h3>Review exact backup locations</h3><p>Verified capture account: {plan.origin.source_sid} · {plan.origin.source_profile}</p><ul>{plan.folders.map(f=><li key={f.id}>{f.id}: {f.path}</li>)}</ul><label className="check"><input type="checkbox" checked={approved} disabled={busy} onChange={e=>setApproved(e.target.checked)}/>I authorize encrypted capture of all files in these selected locations, which may contain sensitive data.</label><button className="primary" disabled={!ready||!approved} onClick={()=>{const approval=plan.approval;clear();void execute('Backing up personal folders',async()=>{const result=await invoke<Report>('backup_personal_folders',{...auth,ids,approval});setStatus(`Personal folder generation ${result.generation.id} committed: ${result.generation.files} files. Use dedicated recovery or the experimental current-user merge for test data.`);});}}>Back up selected personal folders</button></>}
 </section>;
}

type MappingDestination = {sid: string; path: string};
type MappingPreview = {source_sid: string; source_path: string; destination: MappingDestination; approval: string};
type SavedMapping = {id: string; destination: MappingDestination};

function AccountMapping({auth, id, busy, execute, setStatus, mapping, select}: Props & {
  id: string; mapping: string; select: (id: string) => void;
}) {
  const [destinations, setDestinations] = useState<MappingDestination[] | null>(null);
  const [sid, setSid] = useState('');
  const [rows, setRows] = useState<SavedMapping[] | null>(null);
  const [preview, setPreview] = useState<MappingPreview | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const ready = !!auth.path.trim() && !!auth.secret && !!id && !busy;
  function resetPreview() { setPreview(null); setConfirmed(false); }

  return <div className="probe">
    <h3>Account mapping</h3>
    <p>Pair the account recorded in this backup with an initialized Windows profile. To apply a saved mapping, sign in to the destination account.</p>
    <button disabled={busy} onClick={() => execute('Finding local profiles', async () => {
      setDestinations(null);
      setSid('');
      resetPreview();
      const found = await invoke<MappingDestination[]>('profile_mapping_destinations');
      setDestinations(found);
      setStatus(found.length ? 'Destination profiles loaded.' : 'No accessible, initialized destination profiles found.');
    })}>Find destination profiles</button>
    {destinations && destinations.length > 0 && <label>Destination Windows profile
      <select value={sid} disabled={busy} onChange={event => {setSid(event.target.value); resetPreview();}}>
        <option value="">Choose a profile</option>
        {destinations.map(profile => <option key={profile.sid} value={profile.sid}>{profile.path} · {profile.sid}</option>)}
      </select>
    </label>}
    <button disabled={!ready || !sid} onClick={() => execute('Reviewing account mapping', async () => {
      resetPreview();
      setPreview(await invoke<MappingPreview>('preview_account_mapping', {...auth, id, sid}));
      setStatus('Review the source and destination identities, then re-enter the repository secret.');
    })}>Preview account mapping</button>
    {preview && <>
      <p>Source account {preview.source_sid} · {preview.source_path}</p>
      <p>Destination account {preview.destination.sid} · {preview.destination.path}</p>
      <label className="check"><input type="checkbox" checked={confirmed} disabled={busy} onChange={event => setConfirmed(event.target.checked)} /> I approve this exact account mapping.</label>
      <button className="primary" disabled={!ready || !confirmed} onClick={() => execute('Saving account mapping', async () => {
        resetPreview();
        const saved = await invoke<SavedMapping>('save_account_mapping', {...auth, id, sid, approval: preview.approval, confirmed: true});
        setRows(current => [saved, ...(current ?? [])]);
        select(saved.id);
        setStatus('Account mapping saved. Review the personal folder merge on the destination account.');
      })}>Save approved account mapping</button>
    </>}
    <button disabled={!ready} onClick={() => execute('Finding saved account mappings', async () => {
      const saved = await invoke<SavedMapping[]>('list_account_mappings', {...auth, id});
      setRows(saved);
      if (!saved.some(row => row.id === mapping)) select('');
      setStatus(saved.length ? 'Saved account mappings loaded.' : 'No active account mappings for this backup.');
    })}>Find saved account mappings</button>
    {rows && rows.length > 0 && <label>Account mapping for merge
      <select value={mapping} disabled={busy} onChange={event => select(event.target.value)}>
        <option value="">Map to the signed-in account at merge review</option>
        {rows.map(row => <option key={row.id} value={row.id}>{row.destination.path} · {row.destination.sid} · {row.id.slice(0, 8)}</option>)}
      </select>
    </label>}
  </div>;
}

type MergePlan={folder:string;source_sid:string;source_profile:string;sid:string;root:string;approval:string;items:{source:string[];destination:string[];action:string}[];new_files:number;existing_files:number;renamed_files:number;new_dirs:number};
type MergeResult={created_files:number;created_dirs:number;existing_files:number;completed:boolean;error:string|null};
export function PersonalMerge({auth,id,busy,execute,setStatus}:Props&{id:string}){
 const [folder,setFolder]=useState('Documents'),[plan,setPlan]=useState<MergePlan|null>(null),[approved,setApproved]=useState(false),[result,setResult]=useState<MergeResult|null>(null);
 const [mapping,setMapping]=useState('');
 const selectMapping=(id:string)=>{setMapping(id);setPlan(null);setApproved(false);setResult(null);};
 const ready=!!auth.path.trim()&&!!auth.secret&&!!id&&!busy;
 return <section className="probe"><h2>Merge into my personal folder — experimental</h2><p>Disposable Windows VM only. Select a personal generation with authenticated capture account provenance (0.10.19 or later). Older or generic backups require dedicated recovery. Destination must be inside the verified current user's profile. Files matching content, named streams and archived metadata are skipped; other conflicts receive a deterministic alternate filename. New files are staged and verified before publication, including supported NTFS sparse and compressed files. Existing data, directory metadata, ACLs and accounts are never modified by this workflow. New files inherit destination permissions. ACL-bearing and oversized selections are refused. No general rollback.</p><AccountMapping auth={auth} id={id} busy={busy} execute={execute} setStatus={setStatus} mapping={mapping} select={selectMapping}/><label>Personal folder<select value={folder} disabled={busy} onChange={e=>{setFolder(e.target.value);setPlan(null);setApproved(false);setResult(null);}}>{['Desktop','Documents','Downloads','Music','Pictures','Videos','Favorites','Saved Games'].map(f=><option key={f}>{f}</option>)}</select></label><button disabled={!ready} onClick={()=>execute('Inspecting current-user merge',async()=>{setPlan(null);setApproved(false);setResult(null);setPlan(await invoke<MergePlan>('preview_personal_merge',{...auth,id,folder,mapping:mapping||null}));setStatus('Review all planned destinations; re-enter the repository secret to approve.');})}>Preview personal folder merge</button>{plan&&<><p>Archived capture account: {plan.source_sid} · {plan.source_profile}</p><p>Destination: {plan.root} · verified user SID: {plan.sid}</p><p>{plan.new_files} new files ({plan.renamed_files} renamed conflicts), {plan.existing_files} existing matching files, {plan.new_dirs} new folders.</p><div className="table-scroll"><table><thead><tr><th>Archived path</th><th>Destination relative path</th><th>Action</th></tr></thead><tbody>{plan.items.map(i=><tr key={i.source.join('\\')}><td>{i.source.join('\\')}</td><td>{i.destination.join('\\')}</td><td>{i.action.replaceAll('_',' ')}</td></tr>)}</tbody></table></div><label className="check"><input type="checkbox" disabled={busy} checked={approved} onChange={e=>setApproved(e.target.checked)}/> I approve these exact destinations and the displayed source-to-destination account mapping in this disposable test profile. I understand new files inherit local access permissions.</label><button className="primary" disabled={!ready||!approved} onClick={()=>{setApproved(false);void execute('Merging approved files',async()=>{try{const r=await invoke<MergeResult>('execute_personal_merge',{...auth,id,folder,mapping:mapping||null,approval:plan.approval,confirmed:true});setResult(r);setStatus(r.completed?'Approved merge completed. Verify test output.':'Merge stopped. Inspect output and re-preview before resuming.');}finally{setPlan(null);}});}}>Merge approved files</button></>}{result&&<p>{result.created_files} files created, {result.created_dirs} folders created, {result.existing_files} matching files skipped. {result.error??'Completed.'}</p>}</section>;
}
