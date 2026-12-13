import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
type Auth={path:string;secret:string;recovery:boolean};
type App={name:string;version:string;publisher:string;registry_id:string;scope:string;view:string};
type Plan={rows:{source_index:number;application:App;action:string;requires:number[];expected_sha256:string|null}[];order:number[];warnings:string[]};
type Bundle={application:App;sha256:string;size:number;filename:string};
type Props={mode:'backup'|'restore';auth:Auth;id:string;busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(s:string)=>void};
type CatalogPreview = {
  plan: Plan;
  packages: {path: string; expected: {name: string; version: string; publisher: string; sha256: string}}[];
  approval: string;
};
type CatalogReport = {
  completed: boolean; pending: number[];
  steps: {index: number; error: string|null; result: {status: string; exit_code: number}|null}[];
};

function OfflineCatalogWorkflow({auth, id, busy, execute, setStatus}: Props) {
  const [root, setRoot] = useState('');
  const [catalog, setCatalog] = useState('[]');
  const [preview, setPreview] = useState<CatalogPreview|null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const [report, setReport] = useState<CatalogReport|null>(null);
  const ready = !!auth.path.trim() && !!auth.secret && !!id && !!root.trim() && !busy;
  function reset() { setPreview(null); setConfirmed(false); setReport(null); }
  function declarations(): unknown[] {
    const input: unknown = JSON.parse(catalog);
    if (!Array.isArray(input) || !input.length || input.length > 32) throw new Error('Enter 1–32 MSI catalog entries.');
    return input;
  }
  return <section className="probe">
    <h3>Install from an approved local catalog</h3>
    <p>Select a captured application inventory above. Put each MSI in its own folder under the catalog directory. Provide a hash from a trusted publisher or another independent source. Use MSI product codes to identify prerequisites. For an independently reviewed compatible upgrade, set approved_upgrade_from to the source product code.</p>
    <label>Local MSI catalog directory<input value={root} disabled={busy} onChange={event => { setRoot(event.target.value); reset(); }} /></label>
    <label>Approved MSI catalog JSON
      <textarea rows={4} value={catalog} disabled={busy} onChange={event => { setCatalog(event.target.value); reset(); }}
        placeholder='[{"folder":"Editor","file":"editor.msi","sha256":"…","requires":[]}]' />
    </label>
    <button disabled={!ready} onClick={() => execute('Reviewing the offline MSI catalog', async () => {
      reset();
      const plan = await invoke<CatalogPreview>('preview_offline_catalog', {...auth, id, root, catalog: declarations()});
      setPreview(plan);
      setStatus(plan.packages.length ? 'Review the install order, then approve it to proceed.' : 'No eligible MSI packages in this plan.');
    })}>Preview offline catalog</button>
    {preview && <>
      {preview.plan.warnings.map((warning, index) => <p key={index}>{warning}</p>)}
      <ol>{preview.packages.map(pkg => <li key={pkg.path}>{pkg.expected.name} {pkg.expected.version} · {pkg.expected.publisher}<br />{pkg.path}<br /><code>{pkg.expected.sha256}</code></li>)}</ol>
      <ul>{preview.plan.rows.filter(row => !preview.plan.order.includes(row.source_index)).map(row =>
        <li key={row.source_index}>{row.application.name} · {row.action.replaceAll('_', ' ')}</li>)}</ul>
      {preview.approval && <>
        <label className="check"><input type="checkbox" checked={confirmed} disabled={busy || !!report} onChange={event => setConfirmed(event.target.checked)} /> I approve installing these exact packages in the displayed order.</label>
        <button className="primary" disabled={!ready || !confirmed || !!report} onClick={() => execute('Installing approved packages', async () => {
          setConfirmed(false);
          const result = await invoke<CatalogReport>('install_offline_catalog', {...auth, id, root, catalog: declarations(), approval: preview.approval, confirmed: true});
          setReport(result);
          setStatus(result.completed ? 'All approved registrations verified. Open each application to check functionality.' : 'Installation stopped. Review the result before planning another run.');
        })}>Install approved catalog</button>
      </>}
      {report && <ul>{report.steps.map(step => <li key={step.index}>{preview.packages[step.index]?.expected.name} · {step.result?.status.replaceAll('_', ' ') ?? 'Requires attention'}{step.error ? ' · '+step.error : ''}</li>)}</ul>}
    </>}
 </section>;
}

export function InstallerWorkflow({mode,auth,id,busy,execute,setStatus}:Props){
 const [inventory,setInventory]=useState(''),[catalog,setCatalog]=useState('[]'),[plan,setPlan]=useState<Plan|null>(null),[index,setIndex]=useState(''),[source,setSource]=useState(''),[sha,setSha]=useState(''),[destination,setDestination]=useState(''),[bundle,setBundle]=useState<Bundle|null>(null),[approved,setApproved]=useState(false);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy, hashOk=/^[a-f0-9]{64}$/.test(sha), generation=mode==='backup'?inventory:id;
 function invalidate(){setApproved(false);setBundle(null);}
 const selected=plan?.rows.find(r=>String(r.source_index)===index);
 return <section className="probe"><h2>Offline MSI reconstruction</h2><p>Collect a vendor-authorized MSI for an exact source application. You must obtain its expected SHA-256 from an independent trusted source. Package identity and hash are checked; Authenticode, prerequisites, licensing and actual installation are not verified. This staging workflow never launches the installer. A separate experimental interactive installation screen requires independent review and consent.</p>
 {mode==='backup'?<>
 <label>Application inventory generation ID<input value={inventory} disabled={busy} onChange={e=>{setInventory(e.target.value);setPlan(null);setIndex('');invalidate();}}/></label>
 <button disabled={!ready||!generation} onClick={()=>execute('Loading source applications',async()=>{setPlan(null);setIndex('');invalidate();setPlan(await invoke<Plan>('installer_plan',{...auth,id:generation,candidates:[]}));})}>Load source applications</button>
 <label>Source application<select disabled={busy||!plan} value={index} onChange={e=>{setIndex(e.target.value);invalidate();}}><option value="">Choose application</option>{plan?.rows.map(r=><option key={r.source_index} value={r.source_index}>{r.source_index}: {r.application.name} — {r.application.version} ({r.application.scope}, {r.application.view})</option>)}</select></label>
 {selected&&<p>{selected.application.publisher} · {selected.application.registry_id}</p>}
 <label>Local MSI file path<input disabled={busy} value={source} onChange={e=>{setSource(e.target.value);invalidate();}}/></label>
 </>:<><h3>Dependency plan</h3><p>Use an inventory generation to review a plan. Each declaration has source_index, expected_sha256 and requires (array of source indices). Load an empty array first to obtain indices. Only exact missing MSI identities without inventory warnings become manual candidates.</p>
 <label>Local installer declarations (JSON)<textarea disabled={busy} value={catalog} onChange={e=>{setCatalog(e.target.value);setPlan(null);}}/></label>
 <button disabled={!ready||!id} onClick={()=>execute('Planning application reconstruction',async()=>{setPlan(null);const candidates:unknown=JSON.parse(catalog);if(!Array.isArray(candidates)||candidates.length>256)throw new Error('Expected an array of at most 256 declarations');const r=await invoke<Plan>('installer_plan',{...auth,id,candidates});setPlan(r);setStatus('Review-only plan. No software was installed.');})}>Plan installation order</button>
 {plan&&<><p>Manual candidate order: {plan.order.join(' → ')||'None'}</p>{plan.warnings.map((w,i)=><p key={i}>{w}</p>)}<div className="table-scroll"><table><thead><tr><th>Index</th><th>Application</th><th>Version</th><th>Assessment</th><th>Requires</th></tr></thead><tbody>{plan.rows.map(r=><tr key={r.source_index}><td>{r.source_index}</td><td>{r.application.name}</td><td>{r.application.version}</td><td>{r.action.replaceAll('_',' ')}</td><td>{r.requires.join(', ')}</td></tr>)}</tbody></table></div></>}
 <h3>Verify and stage an installer bundle</h3><p>Select the installer bundle generation (not the inventory generation) above. Use a new, trusted directory. This creates plaintext installer files for manual review, not an installation.</p></>}
 <label>Independently trusted SHA-256 (64 lowercase hex characters)<input disabled={busy} value={sha} onChange={e=>{setSha(e.target.value.trim().toLowerCase());invalidate();}}/></label>
 {mode==='restore'&&<><button disabled={!ready||!id||!hashOk} onClick={()=>execute('Verifying MSI bundle',async()=>{invalidate();setBundle(await invoke<Bundle>('inspect_installer',{...auth,id,expectedSha256:sha}));})}>Verify archived MSI hash</button>
 {bundle&&<p>{bundle.application.name} {bundle.application.version} — {bundle.filename}, {bundle.size} bytes. Archived identity is a claim until native MSI inspection after staging.</p>}
 <label>New staging directory<input value={destination} disabled={busy} onChange={e=>{setDestination(e.target.value);setApproved(false);}}/></label></>}
 <label className="check"><input type="checkbox" disabled={busy} checked={approved} onChange={e=>setApproved(e.target.checked)}/> {mode==='backup'?'I obtained the hash independently and have permission to copy this installer.':'I authorize staging this verified package in the selected new directory for manual review.'}</label>
 {mode==='backup'?<button className="primary" disabled={!ready||!selected||!source||!hashOk||!approved} onClick={()=>{setApproved(false);void execute('Collecting MSI',async()=>{const r=await invoke<{generation:{id:string}}>('capture_installer',{...auth,id:generation,index:Number(index),source,expectedSha256:sha,approved:true});setStatus('Encrypted installer bundle: '+r.generation.id);});}}>Back up selected MSI</button>:<button className="primary" disabled={!ready||!bundle||!destination||!approved} onClick={()=>{setApproved(false);void execute('Staging verified MSI',async()=>{await invoke('stage_installer',{...auth,id,expectedSha256:sha,destination,approved:true});setStatus('Staged and checked package. Review signature, prerequisites and vendor guidance before manual installation.');});}}>Stage MSI for manual review</button>}
  {mode==='restore'&&<OfflineCatalogWorkflow mode={mode} auth={auth} id={id} busy={busy} execute={execute} setStatus={setStatus}/>}
 </section>;
}
