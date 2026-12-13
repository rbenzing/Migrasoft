import React,{useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
const formats = [
 ['wsl_tar','WSL distribution export (.tar)'],['wsl_vhdx','WSL 2 export (.vhdx)'],
 ['docker_images','Docker image export (.tar)'],['docker_volume','Docker volume export (.tar)'],
 ['vm_ova','Virtual machine appliance (.ova)'],['postgres_dump','PostgreSQL custom dump (.dump/.backup)'],
 ['sql_dump','Logical SQL dump (.sql)'],['sqlite_snapshot','SQLite vendor-created snapshot (.db/.sqlite/.sqlite3)'],
 ['git_bundle','Git repository bundle (.bundle)'],['toolchain_manifest','Toolchain/dependency manifest'],['ide_settings','IDE settings export']
] as const;
type Kind=typeof formats[number][0];
type Selection={kind:Kind;source:string};
type Artifact={kind:Kind;filename:string;size:number;sha256:string};
type Bundle={schema:number;artifacts:Artifact[]};
type Preview={bundle:Bundle;sources:string[];approval:string};
type Props={mode:'backup'|'restore';auth:{path:string;secret:string;recovery:boolean};id:string;busy:boolean;execute:(label:string,action:()=>Promise<void>)=>Promise<void>;setStatus:(s:string)=>void};
const blank=():Selection=>({kind:'wsl_tar',source:''});
export function DeveloperExports({mode,auth,id,busy,execute,setStatus}:Props){
 const [rows,setRows]=useState<Selection[]>([blank()]),[preview,setPreview]=useState<Preview|null>(null),[bundle,setBundle]=useState<Bundle|null>(null),[destination,setDestination]=useState(''),[consent,setConsent]=useState(false);
 const ready=!!auth.path.trim()&&!!auth.secret&&!busy;
 function change(next:Selection[]){setRows(next);setPreview(null);setConsent(false);}
 function display(b:Bundle,sources?:string[]){return <div className="table-scroll"><table><thead><tr><th>Export</th><th>Bytes</th><th>SHA-256</th></tr></thead><tbody>{b.artifacts.map((a,i)=><tr key={a.filename}><td>{formats.find(f=>f[0]===a.kind)?.[1]}<br/>{sources?.[i]??a.filename}</td><td>{a.size.toLocaleString()}</td><td style={{overflowWrap:'anywhere'}}>{a.sha256}</td></tr>)}</tbody></table></div>}
 return <section className="probe"><h2>Developer environment exports</h2><p>Collect completed, trusted vendor exports, not live virtual disks or database files. This artifact workflow does not run export or import tools, validate internal data consistency, or inspect archive contents. The separate experimental WSL workflow can create or import a TAR. Exports may contain private keys, credentials or executable content. Review first and use a trusted local directory.</p>
 {mode==='backup'?<>{rows.map((row,i)=><div key={i}><label>Export type {i+1}<select value={row.kind} disabled={busy} onChange={e=>change(rows.map((r,j)=>j===i?{...r,kind:e.target.value as Kind}:r))}>{formats.map(([value,label])=><option key={value} value={value}>{label}</option>)}</select></label><label>Export file path {i+1}<input value={row.source} disabled={busy} onChange={e=>change(rows.map((r,j)=>j===i?{...r,source:e.target.value}:r))}/></label>{rows.length>1&&<button disabled={busy} onClick={()=>change(rows.filter((_,j)=>j!==i))}>Remove export {i+1}</button>}</div>)}
 <button disabled={busy||rows.length>=8} onClick={()=>change([...rows,blank()])}>Add export file</button> <button disabled={!ready||rows.some(r=>!r.source.trim())} onClick={()=>{setPreview(null);setConsent(false);void execute('Hashing developer exports',async()=>{setPreview(await invoke<Preview>('preview_developer',{...auth,selections:rows}));setStatus('Developer export preview ready. Review exact files and hashes.');});}}>Preview developer exports</button>
 {preview&&<>{display(preview.bundle,preview.sources)}<label className="check"><input type="checkbox" disabled={busy} checked={consent} onChange={e=>setConsent(e.target.checked)}/>I reviewed these completed exports and authorize encrypted capture.</label><button className="primary" disabled={!ready||!consent} onClick={()=>{setConsent(false);setPreview(null);void execute('Capturing approved exports',async()=>{const r=await invoke<{generation:{id:string}}>('capture_developer',{...auth,selections:rows,expected:preview.bundle,approval:preview.approval,approved:true});setStatus('Encrypted developer export generation '+r.generation.id);});}}>Back up developer exports</button></>}
 </>:<><button disabled={!ready||!id} onClick={()=>{setBundle(null);setConsent(false);void execute('Verifying developer export contents',async()=>{setBundle(await invoke<Bundle>('inspect_developer',{...auth,id}));setStatus('Developer export hashes verified. Application consistency not verified.');});}}>Inspect developer export generation</button>{bundle&&<>{display(bundle)}<label>New developer review folder<input value={destination} disabled={busy} onChange={e=>{setDestination(e.target.value);setConsent(false);}}/></label><label className="check"><input type="checkbox" checked={consent} disabled={busy} onChange={e=>setConsent(e.target.checked)}/>I authorize plaintext staging in this new trusted review folder; no automatic import.</label><button className="primary" disabled={!ready||!destination.trim()||!consent} onClick={()=>{setConsent(false);void execute('Staging developer exports',async()=>{await invoke('stage_developer',{...auth,id,destination,approved:true});setStatus('Developer exports staged and hash verified; review before manual import.');});}}>Stage developer exports</button></>}</>}
 </section>;
}
