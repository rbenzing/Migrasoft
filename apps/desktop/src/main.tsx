import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './style.css';
import { version } from '../package.json';
import { api, type Overview } from './wizard/api';
import { Backup } from './wizard/Backup';
import { Restore } from './wizard/Restore';
import { Problem, Step, useJob, useLoaded } from './wizard/common';

type Task = 'home' | 'backup' | 'restore';

function Home(props: { overview: Overview; onChoose: (task: Task) => void }) {
  return (
    <Step
      title="Move to a new PC"
      lead="One full backup of your profiles, application data and Windows settings, put back on the new PC."
      actions={<p className="hint">Nothing leaves this PC except to the drive or the PC you choose.</p>}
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

/**
 * Shown when the window opens on a job that is still running, which happens if
 * the window is reloaded part-way. The job's screen is gone, so it is stopped.
 */
function StillRunning(props: { onStopped: () => void }) {
  const status = useJob(true);
  const [stopping, setStopping] = useState(false);
  const ended = status !== null && status.state !== 'running';
  useEffect(() => {
    if (ended) props.onStopped();
  }, [ended]);
  return (
    <Step
      title="A backup or restore is still running"
      lead="It was started before this window was reloaded, and its screen cannot be shown again."
      actions={
        <button
          className="primary"
          disabled={stopping}
          onClick={() => {
            setStopping(true);
            void api.cancel();
          }}
        >
          {stopping ? 'Stopping…' : 'Stop it and start again'}
        </button>
      }
    >
      <p className="hint">Files that were already written or restored stay where they are.</p>
    </Step>
  );
}

function App() {
  const [task, setTask] = useState<Task>('home');
  const [stillRunning, setStillRunning] = useState(false);
  useEffect(() => {
    api.status().then(
      status => setStillRunning(status.state === 'running'),
      () => setStillRunning(false),
    );
  }, []);
  // Loaded again each time the user comes back to the first screen, so a profile
  // added or removed meanwhile is seen. Not while a task is open: that would
  // start the task over.
  const [visits, setVisits] = useState(0);
  const overview = useLoaded<Overview>(() => api.overview(), [visits]);
  const home = () => {
    setTask('home');
    setVisits(now => now + 1);
  };
  let page: React.ReactNode;
  if (stillRunning) {
    page = <StillRunning onStopped={() => setStillRunning(false)} />;
  } else if (!overview.value) {
    page = (
      <Step title="Move to a new PC" actions={null}>
        <Problem>{overview.error}</Problem>
        {!overview.error && <p className="hint">Reading this PC…</p>}
      </Step>
    );
  } else if (task === 'backup') {
    page = <Backup overview={overview.value} onExit={home} />;
  } else if (task === 'restore') {
    page = <Restore overview={overview.value} onExit={home} />;
  } else {
    page = <Home overview={overview.value} onChoose={setTask} />;
  }
  return (
    <div className="app">
      <header className="top">
        <span className="brand">Migrasoft</span>
        <span className="version">v{version}</span>
        <span className="version">pre-release</span>
      </header>
      <main>{page}</main>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
