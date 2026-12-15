// Pieces shared by the backup and restore wizards.
import React, { useEffect, useRef, useState } from 'react';
import { api, count, message, size, type Skipped, type Status } from './api';

/** The page for one step: a heading that takes focus, the content, and the buttons. */
export function Step(props: {
  title: string;
  lead?: React.ReactNode;
  children: React.ReactNode;
  actions: React.ReactNode;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), [props.title]);
  return (
    <section className="step" aria-labelledby="step-title">
      <header className="step-head">
        <h1 id="step-title" tabIndex={-1} ref={heading}>
          {props.title}
        </h1>
        {props.lead && <p className="lead">{props.lead}</p>}
      </header>
      <div className="step-body">{props.children}</div>
      <footer className="step-actions">{props.actions}</footer>
    </section>
  );
}

/** Opens the Windows folder picker and hands over the folder chosen, if one was. */
export function Browse(props: {
  /** What is being looked for, to tell one Browse button from another. */
  what: string;
  onPick: (folder: string) => void;
  onProblem: (problem: string) => void;
}) {
  // The picker keeps the window from being used while it is open. The button
  // is not disabled meanwhile: a disabled button loses the keyboard's place,
  // and the user would come back from the picker to nowhere.
  const open = useRef(false);
  const browse = async () => {
    if (open.current) return;
    open.current = true;
    try {
      const folder = await api.chooseFolder();
      if (folder) props.onPick(folder);
    } catch (failed) {
      props.onProblem(message(failed));
    } finally {
      open.current = false;
    }
  };
  return (
    <button aria-label={`Browse for ${props.what}`} onClick={browse}>
      Browse
    </button>
  );
}

/** Where the user is in the wizard. */
export function Steps(props: { names: string[]; current: number }) {
  return (
    <ol className="steps" aria-label="Steps">
      {props.names.map((name, index) => (
        <li
          key={name}
          className={index === props.current ? 'now' : index < props.current ? 'done' : undefined}
          aria-current={index === props.current ? 'step' : undefined}
        >
          <span className="step-number" aria-hidden="true">
            {index + 1}
          </span>
          {name}
        </li>
      ))}
    </ol>
  );
}

export function Problem(props: { children: React.ReactNode }) {
  return props.children ? (
    <p className="problem" role="alert">
      {props.children}
    </p>
  ) : null;
}

export function Note(props: {
  tone?: 'warning';
  /** Set for a note that appears after the step has opened, so that it is read out. */
  announced?: boolean;
  children: React.ReactNode;
}) {
  return (
    <p className={props.tone === 'warning' ? 'note warning' : 'note'} role={props.announced ? 'status' : undefined}>
      {props.children}
    </p>
  );
}

/** Loads something when the step opens, and says so while it loads or if it fails. */
export function useLoaded<T>(load: () => Promise<T>, deps: React.DependencyList) {
  const [value, setValue] = useState<T | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let current = true;
    setValue(null);
    setError('');
    load().then(
      loaded => current && setValue(loaded),
      failed => current && setError(message(failed)),
    );
    return () => {
      current = false;
    };
    // The caller lists what the load depends on.
  }, deps);
  return { value, error };
}

/** Follows the running backup or restore until it ends. */
export function useJob(running: boolean) {
  const [status, setStatus] = useState<Status | null>(null);
  useEffect(() => {
    if (!running) return;
    let current = true;
    let timer: number | undefined;
    const poll = async () => {
      try {
        const next = await api.status();
        if (!current) return;
        setStatus(next);
        if (next.state === 'running') timer = window.setTimeout(poll, 400);
      } catch (failed) {
        if (current) {
          setStatus({
            state: 'failed', restoring: false, files: 0, bytes: 0, current: '', measuring: false, checking: false,
            total_bytes: 0, receiving: null, incoming: null, choosing: false,
            message: message(failed), backup: null, restore: null, log: '',
          });
        }
      }
    };
    void poll();
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [running]);
  return status;
}

/**
 * Saves the finished job's report where the user will find it, and says where
 * or why not. The result on the screen is gone when the window closes.
 */
export function useSavedReport(text: string) {
  const [saved, setSaved] = useState('');
  const [notSaved, setNotSaved] = useState('');
  // Once, even when React runs effects twice in development.
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    api.saveReport(text).then(
      file => setSaved(`Saved as ${file}`),
      failed => setNotSaved(`This report could not be saved on your desktop. ${message(failed)}`),
    );
  }, []);
  return { saved, notSaved };
}

/** Why a job did not finish and, when it failed, where the log of it is. */
export function Unfinished(props: { status: Status }) {
  const { status } = props;
  return (
    <>
      <Problem>{status.message}</Problem>
      {status.state === 'failed' && status.log && (
        <p className="hint path">A log of what Migrasoft did was saved as {status.log}</p>
      )}
    </>
  );
}

/** Progress while a job runs. */
export function Running(props: { status: Status | null; verb: string }) {
  const { status } = props;
  if (!status || status.measuring) {
    return (
      <div className="running">
        <div className="spinner" aria-hidden="true" />
        <p className="running-count" role="status">
          {status ? 'Counting what to carry' : 'Starting'}
        </p>
        <p className="running-file">Nothing has been written yet.</p>
      </div>
    );
  }
  const known = status.total_bytes > 0;
  // The total is a count made beforehand; files can grow, so never show more than 100.
  const percent = known ? Math.min(100, Math.floor((status.bytes / status.total_bytes) * 100)) : 0;
  const done = `${count(status.files, 'file', 'files')}, ${size(status.bytes)}`;
  return (
    <div className="running">
      {known ? (
        <progress max={100} value={percent} aria-label={`${props.verb} progress`} />
      ) : (
        <div className="spinner" aria-hidden="true" />
      )}
      <p className="running-count" role="status">
        {known ? `${percent}% · ${done} of ${size(status.total_bytes)}` : done}
      </p>
      <p className="running-file">{status.current || `${props.verb}…`}</p>
    </div>
  );
}

/** The items that could not be carried, behind a disclosure. */
export function SkippedList(props: { total: number; listed: Skipped[]; roots: string[] }) {
  if (props.total === 0) return null;
  return (
    <details className="skipped">
      <summary>{count(props.total, 'item was', 'items were')} skipped</summary>
      <div className="scroll">
        <table>
          <thead>
            <tr>
              <th scope="col">Where</th>
              <th scope="col">Item</th>
              <th scope="col">Why</th>
            </tr>
          </thead>
          <tbody>
            {props.listed.map((item, index) => (
              <tr key={index}>
                <td>{props.roots[item.root] ?? ''}</td>
                <td className="path">{item.path}</td>
                <td>{item.reason}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {props.total > props.listed.length && (
        <p className="hint">The first {props.listed.length.toLocaleString('en-US')} are shown.</p>
      )}
    </details>
  );
}

export function Fact(props: { label: string; children: React.ReactNode }) {
  return (
    <div className="fact">
      <dt>{props.label}</dt>
      <dd>{props.children}</dd>
    </div>
  );
}
