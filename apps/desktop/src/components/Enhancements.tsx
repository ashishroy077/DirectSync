import { useEffect, useState } from "react";
import { CheckCircle2, Copy, HardDrive, HeartPulse, QrCode, ShieldCheck, Smartphone, Sparkles, X, Zap } from "lucide-react";
import { formatBytes, getStorageAnalytics } from "../api";
import type { SessionSummary, StorageAnalyticsSummary } from "../types";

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
