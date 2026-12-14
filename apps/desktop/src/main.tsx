import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import './style.css';
import { version } from '../package.json';
import { api, type Overview } from './wizard/api';
import { Backup } from './wizard/Backup';
import { Restore } from './wizard/Restore';
import { Problem, Step, useLoaded } from './wizard/common';

type Task = 'home' | 'backup' | 'restore';

function Home(props: { overview: Overview; onChoose: (task: Task) => void }) {
  return (
    <Step
      title="Move to a new PC"
      lead="One full backup of your profiles, application data and Windows settings, put back on the new PC."
      actions={<p className="hint">Nothing leaves this PC except onto the drive you choose.</p>}
    >
      <div className="tasks">
        <button className="task" onClick={() => props.onChoose('backup')}>
          <span className="task-where">On the old PC</span>
          <strong>Back up this PC</strong>
          <span>Choose what to carry from {props.overview.computer} and where to put it.</span>
        </button>
        <button className="task" onClick={() => props.onChoose('restore')}>
          <span className="task-where">On the new PC</span>
          <strong>Restore to this PC</strong>
          <span>Open a backup and choose what to put back.</span>
        </button>
      </div>
    </Step>
  );
}

function App() {
  const [task, setTask] = useState<Task>('home');
  // Loaded again after each task, so a profile added or removed meanwhile is seen.
  const overview = useLoaded<Overview>(() => api.overview(), [task === 'home']);
  return (
    <div className="app">
      <header className="top">
        <span className="brand">Migrasoft</span>
        <span className="version">v{version}</span>
        <span className="version">pre-release</span>
      </header>
      <main>
        {!overview.value && (
          <Step title="Move to a new PC" actions={null}>
            <Problem>{overview.error}</Problem>
            {!overview.error && <p className="hint">Reading this PC…</p>}
          </Step>
        )}
        {overview.value && task === 'home' && <Home overview={overview.value} onChoose={setTask} />}
        {overview.value && task === 'backup' && (
          <Backup overview={overview.value} onExit={() => setTask('home')} />
        )}
        {overview.value && task === 'restore' && (
          <Restore overview={overview.value} onExit={() => setTask('home')} />
        )}
      </main>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
