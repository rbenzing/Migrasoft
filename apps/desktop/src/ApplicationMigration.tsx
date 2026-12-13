import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
type Auth={path:string;secret:string;recovery:boolean};
type Props={mode:'backup'|'restore';auth:Auth;id:string;busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(s:string)=>void};
type Report={generation:{id:string;files:number}};
type Row={source:{name:string;version:string;publisher:string;scope:string;view:string;registry_id:string};destination_versions:string[];status:'registry_match'|'version_differs'|'version_unknown'|'review_identity'|'not_observed'|'incomplete_destination'};
type Comparison={rows:Row[];source_warnings:string[];destination_warnings:string[]};
const labels:Record<Row['status'],string>={registry_match:'Registry match — not functionality verified',version_differs:'Different version — review',version_unknown:'Unknown version',review_identity:'Ambiguous identity — review',not_observed:'Not observed in registry',incomplete_destination:'Incomplete destination scan'};
type CodePreview = {
  destination: string; items: string[]; omitted: number; approval: string;
  status: 'ready' | 'no_supported_items' | 'already_present' | 'existing_file' | 'restored';
};
const codeStatus: Record<CodePreview['status'], string> = {
  ready: 'Ready to create the configuration file.',
  no_supported_items: 'This file contains no supported preferences.',
  already_present: 'The verified configuration is already present.',
  existing_file: 'A different file already exists. Its contents will be preserved.',
  restored: 'The configuration file was created and verified.',
};

function CodeRestore({auth, id, busy, execute, setStatus}: Props) {
  const [name, setName] = useState('settings.json');
  const [plan, setPlan] = useState<CodePreview|null>(null);
  const [approved, setApproved] = useState(false);
  const ready = !!auth.path.trim() && !!auth.secret && !!id && !busy;
  return <div className="probe">
    <h3>Restore VS Code preferences</h3>
    <p>Choose a VS Code configuration generation and close VS Code. Restore supported editor preferences or navigation shortcuts into a missing file in your default VS Code profile.</p>
    <label>VS Code file to restore<select value={name} disabled={busy} onChange={event => {setName(event.target.value);setPlan(null);setApproved(false);}}>
      <option value="settings.json">settings.json</option>
      <option value="keybindings.json">keybindings.json</option>
    </select></label>
    <button disabled={!ready} onClick={() => execute('Reviewing VS Code preferences', async () => {
      setPlan(null);
      setApproved(false);
      const preview = await invoke<CodePreview>('preview_vscode_restore', {...auth,id,name});
      setPlan(preview);
      setStatus(codeStatus[preview.status]);
    })}>Preview VS Code restore</button>
    {plan && <>
      <p>{plan.destination}</p>
      <p>{codeStatus[plan.status]} {plan.omitted} entries skipped.</p>
      <ul>{plan.items.map(item => <li key={item}>{item}</li>)}</ul>
      {plan.status==='ready' && <>
        <label className="check"><input type="checkbox" checked={approved} disabled={busy} onChange={event => setApproved(event.target.checked)} /> I approve creating this VS Code configuration file with the listed preferences.</label>
        <button className="primary" disabled={!ready||!approved} onClick={() => execute('Restoring VS Code preferences', async () => {
          setApproved(false);
          setPlan(null);
          const result = await invoke<CodePreview>('apply_vscode_restore', {...auth,id,name,approval:plan.approval,confirmed:true});
          setPlan(result);
          setStatus(codeStatus[result.status]);
        })}>Restore approved VS Code preferences</button>
      </>}
    </>}
  </div>;
}

export function ApplicationMigration({mode,auth,id,busy,execute,setStatus}:Props){
 const [report,setReport]=useState<Comparison|null>(null),[folder,setFolder]=useState(''),[selected,setSelected]=useState<string[]>([]),[approved,setApproved]=useState(false);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy;
 return <section className="probe"><h2>Application migration preview</h2><p>Inventory is not proof of installation, functionality, licensing or compatibility. No installers or application commands are executed.</p>
 {mode==='backup'?<><button className="primary" disabled={!ready} onClick={()=>execute('Capturing application inventory',async()=>{const r=await invoke<Report>('capture_app_inventory',auth);setStatus('Encrypted inventory committed: '+r.generation.id);})}>Back up application inventory</button>
 <h3>VS Code configuration adapter</h3><p>Close VS Code first. Choose its trusted User folder (normally %APPDATA%\Code\User). Review these files yourself: settings and keybindings may contain secrets, private paths or executable preferences. No extension data directories, token stores or other files are collected by this adapter.</p>
 <label>VS Code User folder<input value={folder} disabled={busy} onChange={e=>{setFolder(e.target.value);setApproved(false);}}/></label>
 {['settings.json','keybindings.json'].map(name=><label className="check" key={name}><input type="checkbox" checked={selected.includes(name)} disabled={busy} onChange={e=>{setSelected(old=>e.target.checked?[...old,name]:old.filter(x=>x!==name));setApproved(false);}}/>{name}</label>)}
 <label className="check"><input type="checkbox" checked={approved} disabled={busy} onChange={e=>setApproved(e.target.checked)}/> I reviewed the selected files and authorize encrypted capture of their contents.</label>
 <button className="primary" disabled={!ready||!folder.trim()||!selected.length||!approved} onClick={()=>{setApproved(false);void execute('Capturing VS Code files',async()=>{const r=await invoke<Report>('capture_vscode',{...auth,source:folder,selected,approved:true});setStatus(`Captured ${r.generation.files} files in generation ${r.generation.id}. Restore supported preferences or recover the original files to a review folder.`);});}}>Back up selected VS Code files</button></>:<><p>Select an application-inventory generation above to compare registry observations. Use the VS Code adapter below for supported preferences. The new-folder restore keeps the original files for review.</p><button disabled={!ready||!id} onClick={()=>execute('Comparing application inventory',async()=>{setReport(null);const r=await invoke<Comparison>('compare_app_inventory',{...auth,id});setReport(r);setStatus(`Compared ${r.rows.length} source registry observations.`);})}>Compare application inventory</button>{report&&<><p>Source warnings: {report.source_warnings.length}; destination warnings: {report.destination_warnings.length}. Store and unregistered apps may be absent.</p>{[...report.source_warnings,...report.destination_warnings].map((w,i)=><p key={i}>{w}</p>)}<div className="table-scroll"><table><thead><tr><th>Application</th><th>Source version</th><th>Destination versions</th><th>Assessment</th></tr></thead><tbody>{report.rows.map((r,i)=><tr key={i}><td>{r.source.name} ({r.source.scope}, {r.source.view})</td><td>{r.source.version||'Unknown'}</td><td>{r.destination_versions.join(', ')||'None matched'}</td><td>{labels[r.status]}</td></tr>)}</tbody></table></div></>}</>}
 {mode==='restore'&&<CodeRestore mode={mode} auth={auth} id={id} busy={busy} execute={execute} setStatus={setStatus}/>}
 </section>;
}
