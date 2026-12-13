import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './style.css';
import { Icon } from './app/icons';
import type { Ctx, Inventory, Summary, System } from './app/types';
import { SideSwitch, type Side } from './app/ui';
import { groupLabels, viewById, views, type Group, type ViewId } from './app/views';

/** The repository locks itself after this long without a click or a key press. */
const IDLE_LOCK_MS = 10 * 60 * 1000;
const groups: Group[] = ['start', 'files', 'move', 'transfer', 'maintain', 'advanced'];

function repositoryName(path: string) {
  const trimmed = path.trim().replace(/[\\/]+$/, '');
  return trimmed.slice(trimmed.lastIndexOf('\\') + 1) || trimmed;
}

function App() {
  const [view, setView] = useState<ViewId>('home');
  const [path, setPath] = useState(''), [source, setSource] = useState(''), [destination, setDestination] = useState('');
  const [secret, setSecret] = useState(''), [recovery, setRecovery] = useState(false), [createRecovery, setCreateRecovery] = useState(false);
  const [token, setToken] = useState('');
  const [generations, setGenerations] = useState<Summary[]>([]), [id, setId] = useState('');
  const [status, setStatus] = useState('Ready.'), [busy, setBusy] = useState(false);
  const [inventory, setInventory] = useState<Inventory | null>(null), [system, setSystem] = useState<System | null>(null);
  const [confirmed, setConfirmed] = useState(false), [archive, setArchive] = useState('');
  const [pendingPeer, setPendingPeer] = useState(false);
  const [baseline, setBaseline] = useState('');
  const [sides, setSides] = useState<Partial<Record<ViewId, Side>>>({});
  const heading = useRef<HTMLHeadingElement>(null);
  const shown = useRef(view);

  const auth = { path, secret, recovery };
  const ready = !!path.trim() && !!secret && !busy;
  const format = (s: Summary) => `${s.files.toLocaleString()} files · ${s.bytes.toLocaleString()} bytes`;

  async function execute(label: string, action: () => Promise<void>) {
    setBusy(true);
    setStatus(label + '…');
    try { await action(); } catch (e) { setStatus('Operation failed: ' + String(e)); } finally { setBusy(false); }
  }
  function updatePath(value: string) { setPath(value); setBaseline(''); setGenerations([]); setId(''); setConfirmed(false); }
  function lock(message = 'Repository locked.') { setSecret(''); setConfirmed(false); setStatus(message); }
  function navigate(next: ViewId) { setView(next); setConfirmed(false); setStatus('Ready.'); }

  // Lock after a period of inactivity; every click and key press while unlocked restarts the timer.
  useEffect(() => {
    if (!secret) return;
    let timer = window.setTimeout(() => lock('Repository locked after 10 minutes without activity.'), IDLE_LOCK_MS);
    const restart = () => { window.clearTimeout(timer); timer = window.setTimeout(() => lock('Repository locked after 10 minutes without activity.'), IDLE_LOCK_MS); };
    window.addEventListener('pointerdown', restart);
    window.addEventListener('keydown', restart);
    return () => { window.clearTimeout(timer); window.removeEventListener('pointerdown', restart); window.removeEventListener('keydown', restart); };
  }, [secret !== '']);

  // After a navigation, move focus to the new view's title so that keyboard and screen-reader users start there.
  useEffect(() => {
    if (shown.current === view) return;
    shown.current = view;
    heading.current?.focus();
  }, [view]);

  const side: Side = sides[view] ?? 'backup';
  const ctx: Ctx = {
    auth, busy, ready, execute, setStatus, setPendingPeer, format, side,
    path, updatePath, secret, setSecret, recovery, setRecovery, createRecovery, setCreateRecovery, token, setToken,
    source, setSource, baseline, setBaseline, destination, setDestination, archive, setArchive,
    generations, setGenerations, id, setId, confirmed, setConfirmed, system, setSystem, inventory, setInventory,
  };

  const current = viewById(view);
  const navLocked = busy || !!token || pendingPeer;
  const unlocked = !!secret;
  const kind = busy ? 'busy' : status.startsWith('Operation failed') ? 'error' : status === 'Ready.' ? 'idle' : 'ok';

  const item = (v: (typeof views)[number]) => (
    <button key={v.id} className="nav-item" disabled={navLocked} aria-current={view === v.id ? 'page' : undefined} title={v.label} onClick={() => navigate(v.id)}>
      <Icon name={v.icon} />
      <span className="nav-label">{v.label}</span>
    </button>
  );

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand"><strong>Migrasoft</strong><span>v0.10.73</span></div>
        <nav className="nav" aria-label="Main">
          {groups.map(group => {
            const items = views.filter(v => v.group === group);
            if (group === 'advanced') {
              return (
                <details key={group} open={items.some(v => v.id === view) || undefined}>
                  <summary className="nav-item" title="Advanced">
                    <Icon name="advanced" />
                    <span className="nav-label">Advanced</span>
                    <span className="chevron"><Icon name="chevron" size={16} /></span>
                  </summary>
                  {items.map(item)}
                </details>
              );
            }
            return (
              <React.Fragment key={group}>
                {groupLabels[group] && <p className="nav-group">{groupLabels[group]}</p>}
                {items.map(item)}
              </React.Fragment>
            );
          })}
        </nav>
        <div className="sidebar-foot">
          <p><Icon name="lock" size={14} /><span>Local only · No telemetry</span></p>
          <p><Icon name="info" size={14} /><span>Experimental source build</span></p>
        </div>
      </aside>

      <div className="workspace">
        <header className="view-head">
          <div>
            <div className="title-row">
              <h1 ref={heading} tabIndex={-1}>{current.title}</h1>
              {current.badge && <span className="badge">{current.badge}</span>}
            </div>
            <p>{current.summary}</p>
          </div>
          <div className="head-actions">
            {current.directional && <SideSwitch side={side} onChange={next => setSides({ ...sides, [view]: next })} />}
            <div className="repo-chip">
              <button className="where" data-state={unlocked ? 'open' : 'closed'} disabled={navLocked} onClick={() => navigate('repository')} title={path || 'No repository open'}>
                <Icon name={unlocked ? 'unlock' : 'lock'} size={16} />
                <span>{path.trim() ? repositoryName(path) : 'No repository'} · {unlocked ? 'Unlocked' : 'Locked'}</span>
              </button>
              {unlocked && <button disabled={busy} onClick={() => lock()}>Lock</button>}
            </div>
          </div>
        </header>

        <main className="view-body" key={view}>{current.render(ctx, navigate)}</main>

        <footer className="statusbar" data-kind={kind} aria-live="polite" aria-busy={busy}>
          <Icon name={kind === 'busy' ? 'busy' : kind === 'error' ? 'alert' : kind === 'ok' ? 'check' : 'info'} />
          <p className="message" role="status" title={status}>{status}</p>
          {busy && <p className="busy-note">Do not unplug storage or close the program while an operation is running.</p>}
        </footer>
      </div>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(<React.StrictMode><App /></React.StrictMode>);
