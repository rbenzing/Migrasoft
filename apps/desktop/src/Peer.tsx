import React,{useEffect,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
type Address={address:string;mask:string;interface_index:number};
type Transfer={bytes:number;sha256:string};
type Props={busy:boolean; execute:(label:string,action:()=>Promise<void>)=>Promise<void>; setStatus:(s:string)=>void; setPending:(v:boolean)=>void};
export function Peer({busy,execute,setStatus,setPending}:Props){
 const [role,setRole]=useState<'send'|'receive'>('receive'),[address,setAddress]=useState(''),[port,setPort]=useState('49372'),[sender,setSender]=useState(''),[destination,setDestination]=useState(''),[max,setMax]=useState('16'),[code,setCode]=useState(''),[prepared,setPrepared]=useState(false),[archive,setArchive]=useState(''),[consent,setConsent]=useState(false);
 const [addresses,setAddresses]=useState<Address[]>([]);
 const [discovered,setDiscovered]=useState<string[]>([]),[advertising,setAdvertising]=useState(false);
 useEffect(()=>{
   if(!advertising)return;
   const timeout=window.setTimeout(()=>setAdvertising(false),60_000);
   return ()=>window.clearTimeout(timeout);
 },[advertising]);
 useEffect(()=>()=>{void invoke('stop_peer_discovery').catch(()=>{});},[]);
 const clear=()=>{setCode('');setPrepared(false);setPending(false);setConsent(false);};
 const describe=(r:Transfer)=>`${r.bytes.toLocaleString()} encrypted archive bytes transferred; SHA-256 ${r.sha256}. Import with the original repository secret to authenticate the backup contents.`;
 const validMax=Number.isInteger(Number(max))&&Number(max)>=1&&Number(max)<=256;
 const validPort=Number.isInteger(Number(port))&&Number(port)>0&&Number(port)<=65535;
 return <section className="probe"><h1>Transfer an encrypted archive</h1><p>Local archive transfer with a private invitation. Use the IPv4 addresses assigned to the intended USB4, Ethernet or Wi-Fi connection. A normal USB-C cable may not support networking. Enter the peer address directly or use local discovery. Windows route preflight checks that the selected local IPv4 matches the best route; this does not prove USB4 traversal.</p><button disabled={busy||prepared} onClick={()=>execute('Reading local IPv4 interfaces',async()=>{setAddresses(await invoke<Address[]>('peer_addresses'));setStatus('Local IPv4 interfaces inspected.');})}>List local IPv4 addresses</button>{addresses.length>0&&<div className="table-scroll"><table><thead><tr><th>IPv4</th><th>Mask</th><th>Interface index</th></tr></thead><tbody>{addresses.map((a,i)=><tr key={i}><td>{a.address}</td><td>{a.mask}</td><td>{a.interface_index}</td></tr>)}</tbody></table></div>}<div className="tabs"><button disabled={busy||prepared} aria-pressed={role==='receive'} onClick={()=>{setRole('receive');clear();setDiscovered([]);if(advertising){setAdvertising(false);void invoke('stop_peer_discovery').catch(()=>{});}}}>Receive</button><button disabled={busy||prepared} aria-pressed={role==='send'} onClick={()=>{setRole('send');clear();setDiscovered([]);}}>Send</button></div>
 {role==='receive'?<><label>Receiver local IPv4<input disabled={busy||prepared} value={address} onChange={e=>{setAddress(e.target.value);setConsent(false);setDiscovered([]);}} placeholder="169.254.10.20"/></label><label>Local TCP port<input disabled={busy||prepared} inputMode="numeric" value={port} onChange={e=>{setPort(e.target.value);setConsent(false);}}/></label><button disabled={busy||prepared||!address.trim()} onClick={()=>void execute('Finding nearby senders',async()=>{
   setDiscovered([]);
   const peers=await invoke<string[]>('find_peers',{sourceIp:address});
   setDiscovered(peers);
   setStatus(peers.length?'Choose the sender by matching its displayed IPv4 address.':'No advertising sender found on this interface.');
 })}>Find nearby senders</button>
 {discovered.length>0&&<label>Discovered sender IPv4<select value="" disabled={busy||prepared} onChange={e=>{
   setSender(e.target.value);setConsent(false);setDiscovered([]);
 }}><option value="">Choose a sender</option>{discovered.map(ip=><option key={ip}>{ip}</option>)}</select></label>}
 <label>Expected sender IPv4<input disabled={busy||prepared} value={sender} onChange={e=>{setSender(e.target.value);setConsent(false);}} placeholder="169.254.10.21"/></label><label>New destination .migra file<input disabled={busy||prepared} value={destination} onChange={e=>{setDestination(e.target.value);setConsent(false);}} placeholder="C:\Test\Received.migra"/></label><label>Maximum archive size (GiB, 1–256)<input disabled={busy||prepared} inputMode="numeric" value={max} onChange={e=>{setMax(e.target.value);setConsent(false);}}/></label><label className="check"><input type="checkbox" disabled={busy||prepared} checked={consent} onChange={e=>setConsent(e.target.checked)}/> I approve one archive from this sender to this new file, including limited automatic reconnects.</label><button className="primary" disabled={busy||prepared||!consent||!validMax||!validPort||!address.trim()||!sender.trim()||!destination.trim()} onClick={()=>void execute('Preparing invitation',async()=>{const invitation=await invoke<string>('prepare_peer',{address:`${address}:${port}`,expected:sender,destination,maxBytes:Number(max)*1024**3});setCode(invitation);setPrepared(true);setPending(true);setStatus('Invitation prepared. Privately share it with the sender; start receiving before sending. Expires in five minutes.');})}>Prepare invitation</button>
 {prepared&&<div className="recovery"><strong>Private transfer invitation</strong><p>Share this entire code directly with the intended sender through a trusted channel. Do not publish it or send it over the untrusted connection. It contains a secret.</p><label>Invitation code<textarea readOnly value={code} rows={5} onFocus={e=>e.target.select()}/></label><div className="tabs"><button className="primary" disabled={busy} onClick={()=>{setCode('');void execute('Waiting for sender',async()=>{try{const r=await invoke<Transfer>('receive_peer');setStatus(describe(r));}finally{clear();}});}}>Start receiving</button><button className="danger" disabled={busy} onClick={()=>void execute('Discarding invitation',async()=>{await invoke('discard_peer');clear();setStatus('Invitation discarded.');})}>Discard invitation</button></div></div>}
 </>:<><label>Private invitation from receiver<textarea rows={4} disabled={busy} value={code} onChange={e=>{setCode(e.target.value);setConsent(false);}}/></label><label>Sender local IPv4<input disabled={busy||advertising} value={sender} onChange={e=>{setSender(e.target.value);setConsent(false);}}/></label>
 <button disabled={busy||(!advertising&&!sender.trim())} onClick={()=>void execute(advertising?'Stopping discovery':'Advertising sender',async()=>{
   if(advertising){
     await invoke('stop_peer_discovery');setAdvertising(false);setStatus('Discovery stopped.');
   }else{
     await invoke('advertise_peer',{sourceIp:sender});setAdvertising(true);
     setStatus('Advertising this IPv4 address for up to 60 seconds. The receiver still needs to share a private invitation.');
   }
 })}>{advertising?'Stop advertising':'Advertise this sender'}</button>
 <label>Existing encrypted .migra archive<input disabled={busy} value={archive} onChange={e=>{setArchive(e.target.value);setConsent(false);}}/></label><label className="check"><input type="checkbox" disabled={busy} checked={consent} onChange={e=>setConsent(e.target.checked)}/> I approve sending this encrypted archive to the holder of this invitation.</label><button className="primary" disabled={busy||!consent||!code.trim()||!sender.trim()||!archive.trim()} onClick={()=>{const invitation=code.trim();clear();setAdvertising(false);void execute('Sending archive',async()=>{const r=await invoke<Transfer>('send_peer',{code:invitation,sourceIp:sender,archive});setStatus(describe(r));});}}>Send archive</button></>}
 <details><summary>What the receiver needs</summary><p className="hint">Receiver needs a trusted local NTFS folder, sufficient free space and approved Windows firewall access. Brief interruptions can reconnect automatically within the invitation. If the session ends, prepare a fresh invitation for the same destination and send the unchanged archive. Every resume verifies the retained prefix. Partial and lock files may remain; use trusted local storage and do not edit them during transfer. If prefix verification fails, choose a different destination or inspect the retained partial offline. Never disable the firewall. Do not close the program while transferring. Transport success does not mean the archive can be restored.</p></details></section>;
}
