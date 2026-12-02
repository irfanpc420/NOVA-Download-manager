import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { Activity, ArrowDownToLine, CheckCircle2, Download, FolderOpen, Gauge, Link2, ShieldCheck, Trash2, XCircle, Ban, RefreshCw, RotateCcw } from "lucide-react";

type Progress = { task_id: string; received_bytes: number; total_bytes: number | null; resumed: boolean };
type StateUpdate = { task_id: string; state: Task["state"] };
type Task = { id: string; url: string; destination: string; state: "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted"; received: number; total: number | null; error?: string; created_at?: string };
type StoredTask = { id: string; url: string; destination: string; state: Task["state"]; received_bytes: number; total_bytes: number | null; error: string | null; created_at: string };

const formatBytes = (n: number) => {
  if (!Number.isFinite(n) || n < 0) return "—";
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"]; let value = n / 1024; let i = 0;
  while (value >= 1024 && i < units.length - 1) { value /= 1024; i++; }
  return `${value.toFixed(1)} ${units[i]}`;
};
const filenameFromUrl = (value: string) => {
  try { const name = new URL(value).pathname.split("/").filter(Boolean).pop(); return name || "download.bin"; }
  catch { return "download.bin"; }
};

export default function App() {
  const [url, setUrl] = useState("");
  const [tasks, setTasks] = useState<Task[]>([]);
  const [notice, setNotice] = useState("Ready for your first download");

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let unlistenState: (() => void) | undefined;
    listen<Progress>("download-progress", (event) => {
      const p = event.payload;
      setTasks(old => old.map(t => t.id === p.task_id ? { ...t, received: p.received_bytes, total: p.total_bytes, state: "running" } : t));
    }).then(fn => { unlisten = fn; });
    listen<StateUpdate>("download-state", (event) => {
      const update = event.payload;
      setTasks(old => old.map(t => t.id === update.task_id ? { ...t, state: update.state } : t));
    }).then(fn => { unlistenState = fn; });
    invoke<StoredTask[]>("list_downloads").then(rows => setTasks(rows.map(row => ({
      id: row.id, url: row.url, destination: row.destination, state: row.state,
      received: row.received_bytes, total: row.total_bytes, error: row.error ?? undefined, created_at: row.created_at,
    })))).catch(error => setNotice(String(error)));
    return () => { unlisten?.(); unlistenState?.(); };
  }, []);

  const completed = useMemo(() => tasks.filter(t => t.state === "completed").length, [tasks]);
  const active = useMemo(() => tasks.filter(t => t.state === "running").length, [tasks]);

  async function addDownload() {
    const clean = url.trim();
    if (!/^https?:\/\//i.test(clean)) { setNotice("Enter a valid HTTP or HTTPS URL."); return; }
    const destination = await save({ defaultPath: filenameFromUrl(clean), title: "Save download as" });
    if (!destination) return;
    const id = crypto.randomUUID();
    setTasks(old => [{ id, url: clean, destination, state: "queued", received: 0, total: null }, ...old]);
    setUrl(""); setNotice("Starting download…");
    try {
      const result = await invoke<{ received_bytes: number; total_bytes: number | null }>("start_download", { taskId: id, url: clean, destination });
      setTasks(old => old.map(t => t.id === id ? { ...t, state: "completed", received: result.received_bytes, total: result.total_bytes } : t));
      setNotice("Download completed.");
    } catch (e) {
      const message = String(e);
      const state = message.toLowerCase().includes("cancelled") ? "cancelled" : "failed";
      setTasks(old => old.map(t => t.id === id ? { ...t, state, error: message } : t));
      setNotice(message);
    }
  }


  async function resumeTask(task: Task) {
    setTasks(old => old.map(t => t.id === task.id ? { ...t, state: "queued", error: undefined } : t));
    setNotice("Resuming download…");
    try {
      const result = await invoke<{ received_bytes: number; total_bytes: number | null }>("start_download", {
        taskId: task.id, url: task.url, destination: task.destination,
      });
      setTasks(old => old.map(t => t.id === task.id ? { ...t, state: "completed", received: result.received_bytes, total: result.total_bytes, error: undefined } : t));
      setNotice("Download completed.");
    } catch (e) {
      const message = String(e);
      const state = message.toLowerCase().includes("cancelled") ? "cancelled" : "failed";
      setTasks(old => old.map(t => t.id === task.id ? { ...t, state, error: message } : t));
      setNotice(message);
    }
  }

  async function retryFreshTask(task: Task) {
    setNotice("Discarding partial data…");
    try {
      await invoke("discard_partial", { taskId: task.id });
      setNotice("Partial data discarded. Restarting from scratch…");
      await resumeTask(task);
    } catch (error) { setNotice(String(error)); }
  }

  async function cancelTask(id: string) {
    try { await invoke("cancel_download", { taskId: id }); setNotice("Cancellation requested…"); }
    catch (error) { setNotice(String(error)); }
  }

  async function removeTask(id: string) {
    try { await invoke("delete_download", { taskId: id }); setTasks(old => old.filter(t => t.id !== id)); }
    catch (error) { setNotice(String(error)); }
  }

  return <main className="shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark">N</div><div><b>NOVA</b><span>DOWNLOAD MANAGER</span></div></div>
      <div className="nav active"><Download size={17}/> Downloads</div>
      <div className="nav"><Gauge size={17}/> Queue</div>
      <div className="nav"><Activity size={17}/> Activity</div>
      <div className="sidebar-bottom"><ShieldCheck size={16}/> Local-first · No account</div>
    </aside>
    <section className="content">
      <header className="topbar"><div><div className="eyebrow">WORKSPACE / DOWNLOADS</div><h1>Downloads</h1></div><div className="system-pill"><span className="pulse"/> Engine ready</div></header>
      <section className="hero">
        <div className="hero-copy"><div className="eyebrow">TRANSFER CENTER</div><h2>Everything you download.<br/><em>Under your control.</em></h2><p>Secure, reliable transfers across your devices. Add a link to get started.</p></div>
        <div className="hero-art"><div className="orbit orbit-one"/><div className="orbit orbit-two"/><div className="hero-icon"><ArrowDownToLine size={46}/></div><div className="spark spark-one"/><div className="spark spark-two"/></div>
      </section>
      <section className="add-panel">
        <div className="panel-title"><div className="icon-box"><Link2 size={18}/></div><div><b>New download</b><span>Paste a direct HTTP or HTTPS link</span></div></div>
        <div className="input-row"><input value={url} onChange={e => setUrl(e.target.value)} onKeyDown={e => e.key === "Enter" && addDownload()} placeholder="https://example.com/file.zip" aria-label="Download URL"/><button onClick={addDownload} disabled={!url.trim()}><Download size={17}/>Add download</button></div>
        <div className="panel-foot"><ShieldCheck size={14}/> Files are saved only to the destination you choose.</div>
      </section>
      <section className="stats">
        <div className="stat"><span>ALL DOWNLOADS</span><b>{tasks.length.toString().padStart(2,"0")}</b><small>Saved in this workspace</small></div>
        <div className="stat"><span>ACTIVE</span><b>{active.toString().padStart(2,"0")}</b><small>Currently transferring</small></div>
        <div className="stat"><span>COMPLETED</span><b>{completed.toString().padStart(2,"0")}</b><small>Successfully saved</small></div>
      </section>
      <section className="list-panel">
        <div className="list-head"><div><h3>Recent downloads</h3><p>Your current transfer activity</p></div><span className="count">{tasks.length} ITEMS</span></div>
        {tasks.length === 0 ? <div className="empty"><div className="empty-icon"><FolderOpen size={25}/></div><b>No downloads yet</b><span>Your downloads will appear here once you add a link.</span></div> :
          <div className="task-list">{tasks.map(task => <article className="task" key={task.id}><div className="file-icon"><Download size={18}/></div><div className="task-main"><div className="task-name">{filenameFromUrl(task.url)}</div><div className="task-path">{task.destination}</div><div className="progress"><i style={{width: task.total ? `${Math.min(100, task.received / task.total * 100)}%` : task.state === "completed" ? "100%" : "4%"}}/></div><small>{formatBytes(task.received)}{task.total ? ` / ${formatBytes(task.total)}` : ""}</small>{task.error && <small className="error">{task.error}</small>}</div><div className={`state ${task.state}`}>{task.state === "completed" ? <CheckCircle2 size={15}/> : task.state === "failed" ? <XCircle size={15}/> : <Activity size={15}/>} {task.state}</div>{task.state === "running" && <button className="icon-button" title="Cancel download" onClick={() => cancelTask(task.id)}><Ban size={16}/></button>}{["cancelled", "interrupted", "failed"].includes(task.state) && <button className="icon-button" title="Resume download" onClick={() => resumeTask(task)}><RefreshCw size={16}/></button>}{["cancelled", "interrupted", "failed"].includes(task.state) && <button className="icon-button" title="Retry from scratch (discard partial data)" onClick={() => retryFreshTask(task)}><RotateCcw size={16}/></button>}{task.state !== "running" && <button className="icon-button" title="Remove from history" onClick={() => removeTask(task.id)}><Trash2 size={16}/></button>}</article>)}</div>}
      </section>
      <footer><span>NOVA DOWNLOAD MANAGER <b>0.1.0</b></span><span>{notice}</span></footer>
    </section>
  </main>;
}