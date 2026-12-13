import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {ViewTabs} from './app/ui';
type Summary={id:string;timestamp:number;files:number;directories:number;bytes:number};
type Preview={active:Summary[];retired:Summary[];suggested_retire:string[];plan_id:string;keep_latest:number};
type Purge={generation:Summary;plan_id:string;active_remaining:number;retired_remaining:number;manifest_bytes:number;newly_unreferenced_objects:number;newly_unreferenced_bytes:number};
type Interrupted={approval:string;files:number;published_aliases:number;bytes:number};
type Cleanup={plan_id:string;objects:number;bytes:number};
type Repair={approval:string;missing:number;corrupt:number;unavailable:number;bytes:number};
type ManifestLocation='active'|'retired';
type RepairSource={generation:Summary;location:ManifestLocation};
type ManifestRepair={target:ManifestLocation;donor:ManifestLocation;approval:string;generation:Summary;damaged_manifest:boolean;missing_chunks:number;damaged_chunks:number;required_bytes:number};
type Props={auth:{path:string;secret:string;recovery:boolean};busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(s:string)=>void;onChanged:()=>void};
export function Retention({auth,busy,execute,setStatus,onChanged}:Props){
 const [keep,setKeep]=useState('3'),[plan,setPlan]=useState<Preview|null>(null),[choice,setChoice]=useState(''),[confirmed,setConfirmed]=useState(false);
 const [purgeId,setPurgeId]=useState(''),[archive,setArchive]=useState(''),[purge,setPurge]=useState<Purge|null>(null),[typedId,setTypedId]=useState('');
 const [interrupted,setInterrupted]=useState<Interrupted|null>(null),[interruptedApproved,setInterruptedApproved]=useState(false);
 const [cleanup,setCleanup]=useState<Cleanup|null>(null),[cleanupConfirmed,setCleanupConfirmed]=useState(false);
 const [donor,setDonor]=useState(''),[repair,setRepair]=useState<Repair|null>(null),[repairConfirmed,setRepairConfirmed]=useState(false);
 const [manifestId,setManifestId]=useState(''),[location,setLocation]=useState<ManifestLocation>('active'),[manifest,setManifest]=useState<ManifestRepair|null>(null),[manifestApproved,setManifestApproved]=useState(false);
 const [repairSources,setRepairSources]=useState<RepairSource[]|null>(null);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy;
 const valid=/^[1-9][0-9]{0,4}$/.test(keep)&&Number(keep)<=10000;
 const reset=()=>{setPlan(null);setChoice('');setConfirmed(false);};
 const reactivate=choice.startsWith('reactivate:');
 const id=choice.split(':')[1]??'';
 const label=(g:Summary)=>`${new Date(g.timestamp*1000).toLocaleString()} — ${g.files} files — ${g.id}`;
 // The donor repository is shared by Repair and Recover, so both tabs show the same field.
 const donorField=<label>Separate matching repository directory<input disabled={busy} value={donor} onChange={e=>{setDonor(e.target.value);setRepairSources(null);setRepair(null);setRepairConfirmed(false);setManifest(null);setManifestApproved(false);}}/></label>;
 return <ViewTabs label="Retention" items={[{id:'policy',label:'Retention',content:<section className="probe"><h2>Backup retention (reversible)</h2><p>Keep at least the newest selected number of active generations. Retirement hides one older generation from normal recovery lists but retains its encrypted manifest and all chunks. Reactivate to restore it, or export a retired generation directly. No disk space is reclaimed.</p><p className="hint">All generation types share this policy; review the full ID carefully. Use only a trusted local repository with no other process or computer accessing it. Do not downgrade after retirement.</p>
 <label>Keep newest generations<input type="number" min={1} max={10000} value={keep} disabled={busy} onChange={e=>{setKeep(e.target.value);reset();}}/></label>
 <button disabled={!ready||!valid} onClick={()=>execute('Preparing retention preview',async()=>{reset();const p=await invoke<Preview>('preview_retention',{...auth,keepLatest:Number(keep)});setPlan(p);setStatus('Retention preview ready. Approve the action to change a generation.');})}>Preview retention</button>
 {plan&&<div><p>{plan.active.length} active · {plan.retired.length} retired · {plan.suggested_retire.length} eligible for retirement</p><label>Generation action<select value={choice} disabled={busy} onChange={e=>{setChoice(e.target.value);setConfirmed(false);}}><option value="">Choose an action</option><optgroup label="Retire older active generation">{plan.active.filter(g=>plan.suggested_retire.includes(g.id)).map(g=><option key={g.id} value={'retire:'+g.id}>{label(g)}</option>)}</optgroup><optgroup label="Reactivate retired generation">{plan.retired.map(g=><option key={g.id} value={'reactivate:'+g.id}>{label(g)}</option>)}</optgroup></select></label>
 <label className="check"><input type="checkbox" checked={confirmed} disabled={busy||!choice} onChange={e=>setConfirmed(e.target.checked)}/> I approve this generation action and confirm no other reader or writer is using the repository.</label><button className="primary" disabled={!ready||!choice||!confirmed} onClick={()=>{setConfirmed(false);void execute('Changing retention',async()=>{try{const result=await invoke<Preview>('change_retention',{...auth,keepLatest:plan.keep_latest,id,reactivate,approval:plan.plan_id});setPlan(result);setChoice('');setStatus(reactivate?'Generation reactivated.':'Generation retired. All encrypted content retained.');}catch(e){reset();throw e;}finally{onChanged();}});}}>{reactivate?'Reactivate selected generation':'Retire selected generation'}</button></div>}
 </section>},{id:'purge',label:'Export or purge',content:<section className="probe"><h2>Export or permanently purge a retired generation</h2><p>Export and verify a separate archive before deleting a backup you might need. Purging removes only the selected retired manifest. Data objects remain until a separate orphan cleanup is approved. Never purge while investigating missing backups or using an unverified network repository.</p>
 <label>Retired generation ID<input disabled={busy} value={purgeId} onChange={e=>{setPurgeId(e.target.value);setPurge(null);setTypedId('');}}/></label>
 <label>New retired archive path<input disabled={busy} value={archive} onChange={e=>setArchive(e.target.value)}/></label>
 <button className="primary" disabled={!ready||!archive.trim()||!/^[0-9a-f]{32}$/.test(purgeId)} onClick={()=>execute('Exporting retired generation',async()=>{const result=await invoke<Summary>('export_retired',{...auth,id:purgeId,destination:archive});setStatus(`Exported ${result.id}. Verify the archive by importing it to a separate repository.`);})}>Export retired generation</button>
 <button disabled={!ready||!/^[0-9a-f]{32}$/.test(purgeId)} onClick={()=>execute('Previewing permanent retirement purge',async()=>{setPurge(null);setTypedId('');setPurge(await invoke<Purge>('preview_retired_purge',{...auth,id:purgeId}));setStatus('Purge preview ready. Re-enter the repository secret to approve.');})}>Preview permanent purge</button>
 {purge&&<div><p>{label(purge.generation)} · {purge.active_remaining} active and {purge.retired_remaining} retired backups remain. {purge.manifest_bytes.toLocaleString()} manifest bytes removed; {purge.newly_unreferenced_objects} objects ({purge.newly_unreferenced_bytes.toLocaleString()} bytes) may become eligible for separate cleanup.</p><label>Type the full generation ID to permanently delete its manifest<input disabled={busy} value={typedId} onChange={e=>setTypedId(e.target.value)}/></label><button className="danger" disabled={!ready||typedId!==purge.generation.id||purgeId!==purge.generation.id} onClick={()=>execute('Purging retired manifest',async()=>{try{const result=await invoke<{generation_id:string;manifest_bytes:number}>('purge_retired',{...auth,id:purgeId,approval:purge.plan_id,typedId});setStatus(`Purged ${result.generation_id}. No data chunks were deleted.`);}finally{setPurge(null);setTypedId('');setCleanup(null);setCleanupConfirmed(false);reset();onChanged();}})}>Permanently purge retired manifest</button></div>}
 </section>},{id:'quarantine',label:'Quarantine',content:<section className="probe"><h2>Quarantine interrupted writes</h2>
 <p>Inspect files left by interrupted repository writes and preserve them in repair quarantine. Close other processes using this repository before approving.</p>
 <button disabled={!ready} onClick={()=>execute('Inspecting interrupted writes',async()=>{
   setInterrupted(null);setInterruptedApproved(false);
   const preview=await invoke<Interrupted>('preview_interrupted_stages',auth);
   setInterrupted(preview);setStatus('Interrupted write preview ready. Re-enter the repository secret to approve.');
 })}>Preview interrupted writes</button>
 {interrupted&&<div><p>{interrupted.files} staged files · {interrupted.bytes.toLocaleString()} bytes · {interrupted.published_aliases} already-published aliases</p>
 <label className="check"><input type="checkbox" disabled={busy||interrupted.files===0} checked={interruptedApproved} onChange={e=>setInterruptedApproved(e.target.checked)}/> I approve preserving staged data and clearing these staging names.</label>
 <button className="danger" disabled={!ready||!interruptedApproved||interrupted.files===0} onClick={()=>execute('Quarantining interrupted writes',async()=>{
   setInterruptedApproved(false);
   try {
     const result=await invoke<{quarantined:number;published_aliases:number;bytes:number}>('quarantine_interrupted_stages',{...auth,approval:interrupted.approval,confirmed:true});
     setStatus(`Quarantined ${result.quarantined} stages and cleared ${result.published_aliases} already-published aliases.`);
   } finally {
     setInterrupted(null);setCleanup(null);setCleanupConfirmed(false);onChanged();
   }
 })}>Quarantine approved staged files</button></div>}
 </section>},{id:'orphans',label:'Orphan cleanup',content:<section className="probe"><h2>Orphan cleanup (permanent)</h2><p>Only authenticated chunks that are not referenced by any active or retired backup can be removed. Pending or foreign entries block cleanup. Orphan cleanup never deletes generation manifests. Do not run cleanup while investigating a missing backup manifest: its chunks could appear unreferenced.</p><p className="hint">Experimental: trusted local repositories and disposable data only. Close older versions; do not remove the persistent coordination file.</p>
 <button disabled={!ready} onClick={()=>execute('Checking orphan reachability',async()=>{setCleanup(null);setCleanupConfirmed(false);const p=await invoke<Cleanup>('preview_cleanup',auth);setCleanup(p);setStatus('Cleanup preview ready. Review it, then approve.');})}>Preview orphan cleanup</button>
 {cleanup&&<div><p>{cleanup.objects} orphan objects · {cleanup.bytes.toLocaleString()} bytes of stored content</p><label className="check"><input type="checkbox" checked={cleanupConfirmed} disabled={busy||cleanup.objects===0} onChange={e=>setCleanupConfirmed(e.target.checked)}/> I approve permanent removal of these unreachable objects and confirm no older Migrasoft version or external process is using this repository.</label><button className="danger" disabled={!ready||!cleanupConfirmed||cleanup.objects===0} onClick={()=>{setCleanupConfirmed(false);void execute('Removing verified orphans',async()=>{try{const r=await invoke<{removed:number;bytes:number}>('cleanup_orphans',{...auth,approval:cleanup.plan_id,confirmed:true});setStatus(`Removed ${r.removed} orphan objects (${r.bytes} stored bytes).`);}finally{setCleanup(null);onChanged();}});}}>Permanently remove verified orphans</button></div>}
 </section>},{id:'repair',label:'Repair',content:<section className="probe"><h2>Repair from another backup copy</h2><p>Import a previously exported archive to a separate repository, or use a trusted copy of the same repository with the same secret. Repair authenticates replacement chunks and preserves damaged originals in quarantine. A matching copy is required. For a missing or damaged manifest use the Recover tab.</p>
 {donorField}
 <button disabled={!ready||!donor.trim()} onClick={()=>execute('Checking repair candidates',async()=>{setRepair(null);setRepairConfirmed(false);setRepair(await invoke<Repair>('preview_repository_repair',{...auth,donor}));setStatus('Repair preview ready. Re-enter the repository secret before approving.');})}>Preview repository repair</button>
 {repair&&<div><p>{repair.missing} missing · {repair.corrupt} damaged · {repair.unavailable} unavailable replacements · {repair.bytes.toLocaleString()} replacement bytes</p><label className="check"><input type="checkbox" checked={repairConfirmed} disabled={busy||repair.unavailable>0} onChange={e=>setRepairConfirmed(e.target.checked)}/> I authorize repair using this separate matching repository. Preserve damaged objects in quarantine.</label><button className="primary" disabled={!ready||!repairConfirmed||repair.unavailable>0||repair.missing+repair.corrupt===0} onClick={()=>{setRepairConfirmed(false);void execute('Repairing repository',async()=>{try{const r=await invoke<{repaired:number;quarantined:number;verified_generations:number}>('execute_repository_repair',{...auth,donor,approval:repair.approval,confirmed:true});setStatus(`Repaired ${r.repaired} objects; ${r.quarantined} quarantined; ${r.verified_generations} generations verified.`);}finally{setRepair(null);onChanged();}});}}>Repair approved objects</button></div>}
 </section>},{id:'recover',label:'Recover',content:<section className="probe"><h2>Recover a missing or damaged generation</h2><p>Choose an authenticated generation from the matching donor or enter its exact ID. Select whether the recovered generation should be active or retired. The donor can hold either form. An existing generation in the other target location or an authenticated target manifest blocks repair. All referenced contents must verify before publishing the manifest.</p>
 {donorField}
 <button disabled={!ready||!donor.trim()} onClick={()=>execute('Listing authenticated donor generations',async()=>{
   setRepairSources(null);
   const rows=await invoke<RepairSource[]>('list_manifest_repair_sources',{...auth,donor});
   setRepairSources(rows);setStatus(`Found ${rows.length} authenticated donor manifests.`);
 })}>List donor generations</button>
 {repairSources&&repairSources.length>0&&<label>Choose donor generation<select value={manifestId} disabled={busy} onChange={e=>{
   setManifestId(e.target.value);setManifest(null);setManifestApproved(false);
 }}><option value="">Choose a generation</option>{repairSources.map(row=>
   <option key={row.generation.id} value={row.generation.id}>{row.location} · {label(row.generation)}</option>
 )}</select></label>}
 <label>Recovered generation location<select value={location} disabled={busy} onChange={e=>{
   setLocation(e.target.value as ManifestLocation);setManifest(null);setManifestApproved(false);
 }}><option value="active">Active</option><option value="retired">Retired</option></select></label>
 <label>Exact donor generation ID<input value={manifestId} disabled={busy} onChange={e=>{setManifestId(e.target.value);setManifest(null);setManifestApproved(false);}}/></label>
 <button disabled={!ready||!donor.trim()||!/^[0-9a-f]{32}$/.test(manifestId)} onClick={()=>execute('Previewing named generation recovery',async()=>{setManifest(null);setManifestApproved(false);setManifest(await invoke<ManifestRepair>('preview_manifest_repair',{...auth,donor,id:manifestId,location}));setStatus('Generation recovery preview ready; re-enter the secret to approve.');})}>Preview generation recovery</button>
 {manifest&&<div><p>{label(manifest.generation)} · {manifest.damaged_manifest?'Damaged manifest':'Missing manifest'} · {manifest.missing_chunks} missing and {manifest.damaged_chunks} damaged chunks · {manifest.required_bytes.toLocaleString()} estimated additional bytes</p><p>Donor location: {manifest.donor}. Recovery location: {manifest.target}.</p><label className="check"><input type="checkbox" disabled={busy} checked={manifestApproved} onChange={e=>setManifestApproved(e.target.checked)}/> I approve recovering this exact generation to {location} storage and preserving damaged data in quarantine.</label><button className="primary" disabled={!ready||!manifestApproved} onClick={()=>{setManifestApproved(false);void execute('Recovering named generation',async()=>{try{const r=await invoke<{generation:Summary;repaired_chunks:number;quarantined:number}>('execute_manifest_repair',{...auth,donor,id:manifestId,location,approval:manifest.approval,confirmed:true});setStatus(`Recovered and verified ${r.generation.id}; ${r.repaired_chunks} chunks repaired; ${r.quarantined} damaged items quarantined.`);}finally{setManifest(null);onChanged();}});}}>Recover approved generation</button></div>}
 </section>}]} />;
}
