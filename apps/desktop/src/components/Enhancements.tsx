import { useEffect, useState } from "react";
import { CheckCircle2, Copy, Download, HardDrive, HeartPulse, QrCode, RefreshCw, Lock, ShieldCheck, Smartphone, Sparkles, Users, X, Zap } from "lucide-react";
import { formatBytes, getStorageAnalytics } from "../api";
import type { DeviceProfile, SessionSummary, StorageAnalyticsSummary } from "../types";

export const APP_VERSION = "0.8.0";

function Switch({label,hint,checked,onChange}:{label:string;hint:string;checked:boolean;onChange:(v:boolean)=>void}){
 return <div className="flex items-center justify-between gap-4"><div><div className="text-sm font-semibold">{label}</div><div className="text-xs text-[#47617A]">{hint}</div></div>
 <button type="button" role="switch" aria-checked={checked} aria-label={label} onClick={()=>onChange(!checked)} className={`h-7 w-12 shrink-0 rounded-full p-1 transition ${checked?"bg-[#0D9488]":"bg-[#C3D4E2]"}`}><span className={`block h-5 w-5 rounded-full bg-white transition ${checked?"translate-x-5":""}`}/></button></div>;
}

export function Onboarding({destPath,onDone,onWifi}:{destPath:string;onDone:()=>void;onWifi:()=>void}){
 const [step,setStep]=useState(0);
 const steps=[
  {icon:Smartphone,title:"Connect your phone",body:"Plug in with a USB cable and unlock it. iPhone: tap Trust. Android: choose File transfer."},
  {icon:HardDrive,title:"Choose where photos go",body:`They'll be saved to ${destPath} — on this PC only. Nothing is uploaded.`},
  {icon:CheckCircle2,title:"Press Back Up Now",body:"DirectSync copies only what's new, checks every file, and never deletes anything from your phone."}];
 const S=steps[step]; const Icon=S.icon;
 return <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#0A2540]/60 p-6" role="dialog" aria-modal="true" aria-label="Welcome to DirectSync">
  <div className="w-full max-w-md rounded-3xl bg-white p-8 shadow-2xl">
   <div className="flex items-start justify-between"><div className="flex items-center gap-2 text-sm font-bold text-[#0D9488]"><Sparkles className="h-4 w-4"/>Welcome to DirectSync</div>
   <button type="button" onClick={onDone} aria-label="Skip setup" className="text-[#7A93A8] hover:text-[#0A2540]"><X className="h-5 w-5"/></button></div>
   <div className="mt-8 flex h-16 w-16 items-center justify-center rounded-2xl bg-[#0A2540]"><Icon className="h-8 w-8 text-[#5EEAD4]"/></div>
   <h3 className="mt-5 text-2xl font-bold">{S.title}</h3><p className="mt-2 text-sm leading-relaxed text-[#47617A]">{S.body}</p>
   <div className="mt-6 flex gap-1.5">{steps.map((_,i)=><span key={i} className={`h-1.5 flex-1 rounded-full ${i<=step?"bg-[#0D9488]":"bg-[#D7E3EC]"}`}/>)}</div>
   <div className="mt-6 flex gap-3">
    {step<2?<button type="button" onClick={()=>setStep(step+1)} className="flex-1 rounded-2xl bg-[#0D9488] py-3.5 font-bold text-white hover:bg-[#0F766E]">Next</button>
    :<button type="button" onClick={onDone} className="flex-1 rounded-2xl bg-[#0D9488] py-3.5 font-bold text-white hover:bg-[#0F766E]">Start backing up</button>}
    <button type="button" onClick={onWifi} className="rounded-2xl border border-[#C3D4E2] px-4 font-semibold">No cable? Wi-Fi</button>
   </div><p className="mt-4 text-center text-xs text-[#7A93A8]">Step {step+1} of 3 · Your photos, on your PC. No cloud, no subscription.</p>
  </div></div>;
}

export function Enhancements({destPath,history,freeBytes,autoSyncOnUsb,setAutoSyncOnUsb,autoStartWifi,setAutoStartWifi,weeklyVerify,setWeeklyVerify,onVerify,onWifi,safeVerifiedBytes}:{
 destPath:string;history:SessionSummary[];freeBytes:number|null;
 autoSyncOnUsb:boolean;setAutoSyncOnUsb:(v:boolean)=>void;autoStartWifi:boolean;setAutoStartWifi:(v:boolean)=>void;
 weeklyVerify:boolean;setWeeklyVerify:(v:boolean)=>void;onVerify:()=>void;onWifi:()=>void;safeVerifiedBytes:number|null;}){
 const [stats,setStats]=useState<StorageAnalyticsSummary|null>(null);
 const [copied,setCopied]=useState(false);
 useEffect(()=>{let on=true;getStorageAnalytics(destPath).then(s=>{if(on)setStats(s)}).catch(()=>{});return()=>{on=false}},[destPath]);
 const last=history[0]; const failures=history.reduce((n,s)=>n+s.files_failed,0);
 const avg=history.length?history.reduce((n,s)=>n+s.bytes_transferred,0)/history.length:0;
 const backupsLeft=freeBytes&&avg>0?Math.floor(freeBytes/avg):null;
 const report=safeVerifiedBytes?`DirectSync safe-to-delete report: ${formatBytes(safeVerifiedBytes)} verified on this PC. Review on your phone before deleting; DirectSync never deletes automatically.`:"";
 return <div className="space-y-4">
  <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 space-y-4 shadow-[0_2px_12px_rgba(10,37,64,0.05)]">
   <div className="flex items-center gap-2 font-bold"><Zap className="h-5 w-5 text-[#0D9488]"/>Automatic backup</div>
   <Switch label="Back up when I plug in" hint="Starts by itself when your phone connects by USB" checked={autoSyncOnUsb} onChange={setAutoSyncOnUsb}/>
   <Switch label="Wi-Fi receiver on launch" hint="Ready for QR pairing whenever DirectSync opens" checked={autoStartWifi} onChange={setAutoStartWifi}/>
   <Switch label="Weekly health check" hint="Re-checks every backed-up file once a week" checked={weeklyVerify} onChange={setWeeklyVerify}/>
   <button type="button" onClick={onWifi} className="flex w-full items-center justify-center gap-2 rounded-2xl border border-[#C3D4E2] py-3 text-sm font-semibold hover:bg-[#F3F7FA]"><QrCode className="h-4 w-4 text-[#0D9488]"/>Pair by QR code — no cable</button>
  </section>
  <section className="grid grid-cols-1 gap-4 sm:grid-cols-3">
   <div className="rounded-3xl border border-[#D7E3EC] bg-white p-5">
    <div className="flex items-center gap-2 text-sm font-bold"><HeartPulse className="h-4 w-4 text-[#0D9488]"/>Backup health</div>
    <div className="mt-3 text-2xl font-bold">{last?(failures?`${failures} failed`:"All good ✓"):"No backup yet"}</div>
    <p className="mt-1 text-xs text-[#47617A]">{last?`Last backup ${new Date(last.completed_at??last.started_at).toLocaleDateString()} · ${last.files_transferred.toLocaleString()} copied`:"Your first backup will appear here."}</p>
    {failures>0&&<button type="button" onClick={onVerify} className="mt-3 text-xs font-bold text-[#0D9488]">Check &amp; retry →</button>}
   </div>
   <div className="rounded-3xl border border-[#D7E3EC] bg-white p-5">
    <div className="flex items-center gap-2 text-sm font-bold"><Copy className="h-4 w-4 text-[#0D9488]"/>Duplicates skipped</div>
    <div className="mt-3 text-2xl font-bold">{stats?formatBytes(stats.deduped_bytes_saved):"—"}</div>
    <p className="mt-1 text-xs text-[#47617A]">{stats?`${stats.deduped_files.toLocaleString()} duplicate copies never stored twice · ${stats.unique_stored_files.toLocaleString()} photos kept (${formatBytes(stats.total_stored_bytes)})`:"Run a backup to see duplicate savings."}</p>
    {backupsLeft!==null&&<p className="mt-2 text-xs font-semibold text-[#0A2540]">Space forecast: room for ~{backupsLeft.toLocaleString()} more backups like the last ones.</p>}
   </div>
   <div className="rounded-3xl border border-[#D7E3EC] bg-[#0A2540] p-5 text-white">
    <div className="flex items-center gap-2 text-sm font-bold"><ShieldCheck className="h-4 w-4 text-[#5EEAD4]"/>Safe to delete?</div>
    <div className="mt-3 text-2xl font-bold">{safeVerifiedBytes?formatBytes(safeVerifiedBytes):"Check first"}</div>
    <p className="mt-1 text-xs text-[#B9D2E4]">{safeVerifiedBytes?"Verified on this PC — you could free this much on your phone. We never delete for you.":"Run a health check; we'll tell you exactly what's verified safe to clear."}</p>
    {safeVerifiedBytes?<button type="button" onClick={()=>{void navigator.clipboard?.writeText(report);setCopied(true)}} className="mt-3 text-xs font-bold text-[#5EEAD4]">{copied?"Report copied ✓":"Copy safe-to-delete report"}</button>
    :<button type="button" onClick={onVerify} className="mt-3 text-xs font-bold text-[#5EEAD4]">Run health check →</button>}
   </div>
  </section>
 </div>;
}

function newer(a:string,b:string){const x=a.replace(/^v/,"").split(".").map(Number),y=b.replace(/^v/,"").split(".").map(Number);for(let i=0;i<3;i++){if((x[i]||0)!==(y[i]||0))return (x[i]||0)>(y[i]||0)}return false}

export function UpdateCheck(){
 const [state,setState]=useState<"idle"|"checking"|"current"|"available"|"error">("idle");
 const [latest,setLatest]=useState<string|null>(null);
 const [auto,setAuto]=useState(()=>{try{return localStorage.getItem("directsync-auto-update-check")!=="0"}catch{return true}});
 const check=async(manual=false)=>{setState("checking");try{
   const r=await fetch("https://api.github.com/repos/ashishroy077/DirectSync/releases/latest",{headers:{Accept:"application/vnd.github+json"}});
   if(!r.ok)throw new Error(String(r.status));
   const j=await r.json() as {tag_name?:string}; const tag=j.tag_name??"";
   setLatest(tag); setState(tag&&newer(tag,APP_VERSION)?"available":"current");
 }catch{setState(manual?"error":"idle")}};
 useEffect(()=>{if(auto)void check();/* once on mount */},[]); // eslint-disable-line react-hooks/exhaustive-deps
 return <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 space-y-4 shadow-[0_2px_12px_rgba(10,37,64,0.05)]" aria-label="Updates">
  <div className="flex items-center gap-2 font-bold"><Download className="h-5 w-5 text-[#0D9488]"/>Updates</div>
  <p className="text-sm text-[#47617A]">{state==="available"?`DirectSync ${latest} is available — you're on v${APP_VERSION}. Download the installer and run it; your backups and settings stay put.`
   :state==="current"?`You're up to date (v${APP_VERSION}).`
   :state==="checking"?"Checking GitHub for a newer release…"
   :state==="error"?"Couldn't check just now (offline?). Your backups are unaffected."
   :`You're on v${APP_VERSION}.`}</p>
  <div className="flex flex-wrap gap-3">
   {state==="available"
    ?<a href="https://github.com/ashishroy077/DirectSync/releases/latest" target="_blank" rel="noreferrer" className="rounded-2xl bg-[#0D9488] px-5 py-3 text-sm font-bold text-white hover:bg-[#0F766E]">Download {latest}</a>
    :<button type="button" onClick={()=>void check(true)} disabled={state==="checking"} className="flex items-center gap-2 rounded-2xl border border-[#C3D4E2] px-5 py-3 text-sm font-semibold hover:bg-[#F3F7FA] disabled:opacity-50"><RefreshCw className={`h-4 w-4 text-[#0D9488] ${state==="checking"?"animate-spin":""}`}/>Check for updates</button>}
  </div>
  <Switch label="Check automatically" hint="Once when DirectSync opens — only asks GitHub for the latest version number" checked={auto} onChange={(v)=>{setAuto(v);try{localStorage.setItem("directsync-auto-update-check",v?"1":"0")}catch{}}}/>
 </section>;
}

export function FamilyProfiles({profiles,folders,selectedFolder,connectedName,onSelectFolder,onSaveCurrent,onRename,onRemove,onOpenLibrary}:{
 profiles:Record<string,DeviceProfile>;folders:string[];selectedFolder:string|null;connectedName:string|null;
 onSelectFolder:(f:string)=>void;onSaveCurrent:()=>void;onRename:(udid:string,name:string)=>void;onRemove:(udid:string)=>void;onOpenLibrary:()=>void;}){
 const entries=Object.entries(profiles);
 return <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 space-y-4 shadow-[0_2px_12px_rgba(10,37,64,0.05)]" aria-label="Family phones">
  <div className="flex items-center justify-between gap-3">
   <div className="flex items-center gap-2 font-bold"><Users className="h-5 w-5 text-[#0D9488]"/>Family phones</div>
   {connectedName&&<button type="button" onClick={onSaveCurrent} className="rounded-xl bg-[#0A2540] px-3.5 py-2 text-xs font-bold text-white hover:bg-[#12365C]">Save {connectedName} as a profile</button>}
  </div>
  <p className="text-sm text-[#47617A]">Each phone gets its own folder, settings and history — plug in any family phone and DirectSync remembers it.</p>
  {entries.length===0&&folders.length===0&&<p className="text-sm text-[#7A93A8]">No phones saved yet. Connect a phone and save it here; the next family phone gets its own profile automatically.</p>}
  {entries.map(([udid,prof])=><div key={udid} className="flex flex-wrap items-center gap-3 rounded-2xl border border-[#D7E3EC] bg-[#F3F7FA] px-4 py-3">
    <Smartphone className="h-5 w-5 shrink-0 text-[#0D9488]"/>
    <div className="min-w-0 flex-1">
     <input aria-label={`Profile name for ${prof.displayName}`} defaultValue={prof.displayName} key={prof.displayName}
       onBlur={(e)=>{const v=e.target.value.trim();if(v&&v!==prof.displayName)onRename(udid,v)}}
       className="w-full max-w-xs rounded-lg border border-transparent bg-transparent px-1 py-0.5 text-sm font-bold hover:border-[#C3D4E2] focus:border-[#0D9488] focus:bg-white focus:outline-none"/>
     <div className="truncate px-1 text-xs text-[#47617A]">{prof.customDestPath??"Own folder in your backup folder"} · {prof.excludeScreenshots?"skips screenshots":"backs up everything"}</div>
    </div>
    <button type="button" onClick={onRemove.bind(null,udid)} className="text-xs font-semibold text-[#47617A] hover:text-[#0A2540]">Remove</button>
   </div>)}
  {folders.length>0&&<div>
   <div className="text-sm font-semibold">Browse a phone's photos</div>
   <div className="mt-2 flex flex-wrap gap-2">{folders.map(f=><button key={f} type="button" aria-pressed={selectedFolder===f}
     onClick={()=>{onSelectFolder(f);onOpenLibrary()}}
     className={`rounded-xl px-3.5 py-2 text-sm font-semibold ${selectedFolder===f?"bg-[#0D9488] text-white":"border border-[#C3D4E2] hover:bg-[#F3F7FA]"}`}>{f}</button>)}</div>
  </div>}
 </section>;
}

// --- Encrypted vault / export (AES-256-GCM, PBKDF2-SHA256 210k, WebCrypto) ---
// Real client-side encryption for an exported backup index or any file you pick.
// The password never leaves this PC and is never stored. Backup photos in your
// folder stay readable by design (so My photos / verify keep working); encrypt
// an export here before putting it on a USB drive or sending it anywhere.
const b64=(b:ArrayBuffer|Uint8Array)=>btoa(String.fromCharCode(...new Uint8Array(b as ArrayBuffer)));
const unb64=(t:string)=>Uint8Array.from(atob(t),c=>c.charCodeAt(0));
async function vaultKey(password:string,salt:Uint8Array){
 const base=await crypto.subtle.importKey("raw",new TextEncoder().encode(password),"PBKDF2",false,["deriveKey"]);
 return crypto.subtle.deriveKey({name:"PBKDF2",salt:salt as BufferSource,iterations:210000,hash:"SHA-256"},base,{name:"AES-GCM",length:256},false,["encrypt","decrypt"]);
}
export function PrivacyVault({destPath,history}:{destPath:string;history:SessionSummary[]}){
 const [password,setPassword]=useState("");const [msg,setMsg]=useState<string|null>(null);const [busy,setBusy]=useState(false);
 const strength=password.length>=16?"Strong":password.length>=12?"Good":password.length>=8?"Okay — longer is better":"Use at least 8 characters";
 const download=(name:string,blob:Blob)=>{const a=document.createElement("a");a.href=URL.createObjectURL(blob);a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),4000)};
 const encryptBytes=async(name:string,data:Uint8Array)=>{
  const salt=crypto.getRandomValues(new Uint8Array(16));const iv=crypto.getRandomValues(new Uint8Array(12));
  const key=await vaultKey(password,salt);
  const cipher=await crypto.subtle.encrypt({name:"AES-GCM",iv:iv as BufferSource},key,data as BufferSource);
  return JSON.stringify({app:"DirectSync",kind:"encrypted-export",version:1,name,salt:b64(salt),iv:b64(iv),data:b64(cipher)});
 };
 const run=async(fn:()=>Promise<void>)=>{if(password.length<8){setMsg("Set a password of at least 8 characters first.");return}setBusy(true);setMsg(null);try{await fn()}catch{setMsg("That didn't work — wrong password, or the file is damaged.")}finally{setBusy(false)}};
 const exportIndex=()=>run(async()=>{
  const index=JSON.stringify({exportedAt:new Date().toISOString(),backupFolder:destPath,backups:history.map(h=>({started:h.started_at,completed:h.completed_at,copied:h.files_transferred,failed:h.files_failed,bytes:h.bytes_transferred}))},null,2);
  download("directsync-backup-index.dsyncvault",new Blob([await encryptBytes("backup-index.json",new TextEncoder().encode(index))],{type:"application/json"}));
  setMsg("Encrypted backup index saved. Keep the password safe — without it, nobody (including us) can open it.");
 });
 const encryptFile=(f:File)=>run(async()=>{
  if(f.size>500*1024*1024){setMsg("That file is over 500 MB — zip it first, then encrypt the zip.");return}
  download(`${f.name}.dsyncvault`,new Blob([await encryptBytes(f.name,new Uint8Array(await f.arrayBuffer()))],{type:"application/json"}));
  setMsg(`Encrypted copy of ${f.name} saved.`);
 });
 const decryptFile=(f:File)=>run(async()=>{
  const j=JSON.parse(await f.text()) as {name:string;salt:string;iv:string;data:string};
  const key=await vaultKey(password,unb64(j.salt));
  const plain=await crypto.subtle.decrypt({name:"AES-GCM",iv:unb64(j.iv) as BufferSource},key,unb64(j.data) as BufferSource);
  download(j.name||"directsync-decrypted",new Blob([plain]));
  setMsg(`Decrypted ${j.name} — check your downloads.`);
 });
 return <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 space-y-4 shadow-[0_2px_12px_rgba(10,37,64,0.05)]" aria-label="Encryption">
  <div className="flex items-center gap-2 font-bold"><Lock className="h-5 w-5 text-[#0D9488]"/>Encryption</div>
  <p className="text-sm text-[#47617A]">Lock a copy of your backup index — or any file, like a zip of photos — with AES-256 encryption before it goes on a USB drive or anywhere else. The password stays on this PC and is never stored. Photos in your backup folder stay readable so browsing and health checks keep working.</p>
  <div>
   <label className="text-sm font-semibold" htmlFor="vault-password">Password</label>
   <input id="vault-password" type="password" autoComplete="new-password" value={password} onChange={e=>setPassword(e.target.value)} placeholder="Choose a strong password"
    className="mt-1.5 w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2.5 text-sm focus:border-[#0D9488] focus:outline-none"/>
   <div className="mt-1 text-xs text-[#47617A]">{password?strength:"At least 8 characters — a short sentence works best."}</div>
  </div>
  <div className="flex flex-wrap gap-2">
   <button type="button" disabled={busy} onClick={()=>void exportIndex()} className="rounded-xl bg-[#0A2540] px-4 py-2.5 text-sm font-bold text-white hover:bg-[#12365C] disabled:opacity-50">Encrypt backup index</button>
   <label className="cursor-pointer rounded-xl border border-[#C3D4E2] px-4 py-2.5 text-sm font-semibold hover:bg-[#F3F7FA]">Encrypt a file…
    <input type="file" className="hidden" onChange={e=>{const f=e.target.files?.[0];if(f)void encryptFile(f);e.target.value=""}}/></label>
   <label className="cursor-pointer rounded-xl border border-[#C3D4E2] px-4 py-2.5 text-sm font-semibold hover:bg-[#F3F7FA]">Decrypt a .dsyncvault…
    <input type="file" accept=".dsyncvault,application/json" className="hidden" onChange={e=>{const f=e.target.files?.[0];if(f)void decryptFile(f);e.target.value=""}}/></label>
  </div>
  {msg&&<p className="text-sm font-medium text-[#0A2540]" role="status">{msg}</p>}
 </section>;
}
