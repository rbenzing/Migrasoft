// Restore to this PC: choose the backup, choose what to put back and where, go.
import React, { useEffect, useRef, useState } from 'react';
import {
  api, count, message, size,
  type Application, type BackupInfo, type CarriedSettings, type Drive, type Found, type Overview,
  type RestoreDone,
} from './api';
import { Browse, Fact, Note, Problem, Running, SkippedList, Step, Steps, useJob, useLoaded } from './common';

const STEPS = ['Backup', 'Contents', 'Restore'];
const RECEIVE_STEPS = ['Connect', 'Contents', 'Restore'];

/** What the user chose to put back, and how. */
interface Choice {
  targets: (string | null)[];
  replace_existing: boolean;
  replace_application_data: boolean;
  settings: boolean;
}

interface Opened {
  folder: string;
  password: string | null;
  info: BackupInfo;
}

export function Restore(props: { overview: Overview; onExit: () => void }) {
  const [opened, setOpened] = useState<Opened | null>(null);
  const [started, setStarted] = useState(false);
  const [receiving, setReceiving] = useState(false);
  if (receiving) return <Receive overview={props.overview} onExit={props.onExit} />;
  const step = started ? 2 : opened ? 1 : 0;
  return (
    <>
      <Steps names={STEPS} current={step} />
      {!opened && (
        <ChooseBackup onOpen={setOpened} onReceive={() => setReceiving(true)} onExit={props.onExit} />
      )}
      {opened && !started && (
        <Contents
          overview={props.overview}
          info={opened.info}
          onBack={() => setOpened(null)}
          start={async choice => {
            await api.startRestore({ folder: opened.folder, password: opened.password, ...choice });
            setStarted(true);
          }}
        />
      )}
      {opened && started && <RestoreRun info={opened.info} onExit={props.onExit} />}
    </>
  );
}

/** The code in two groups of four, which is easier to read out and type. */
function spaced(code: string): string {
  return `${code.slice(0, 4)} ${code.slice(4)}`;
}

/** Receive a backup straight from another PC: wait, choose what to put back, restore. */
function Receive(props: { overview: Overview; onExit: () => void }) {
  const [listening, setListening] = useState(false);
  const [problem, setProblem] = useState('');
  const [chosen, setChosen] = useState(false);
  // Started once, even when React runs effects twice in development.
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    api.startReceive().then(
      () => setListening(true),
      failed => setProblem(message(failed)),
    );
  }, []);
  const status = useJob(listening);
  // Leave only once the wait has really ended, so that the next thing the user
  // starts is not refused because this one is still stopping.
  const [leaving, setLeaving] = useState(false);
  const ended = !listening || (status !== null && status.state !== 'running');
  useEffect(() => {
    if (leaving && ended) props.onExit();
  }, [leaving, ended]);
  const stop = () => {
    setLeaving(true);
    void api.cancel();
  };
  const cancel = <button disabled={leaving} onClick={stop}>{leaving ? 'Stopping…' : 'Cancel'}</button>;

  let page: React.ReactNode;
  let step = 0;
  if (problem) {
    page = (
      <Step title="This PC could not start receiving" actions={<button onClick={props.onExit}>Back</button>}>
        <Problem>{problem}</Problem>
        <Note>Another program may be using the connection, or Migrasoft may already be waiting in another window.</Note>
      </Step>
    );
  } else if (status?.state === 'running' && status.choosing && status.incoming && !chosen) {
    step = 1;
    page = (
      <Contents
        overview={props.overview}
        info={status.incoming}
        onBack={stop}
        backLabel={leaving ? 'Stopping…' : 'Cancel'}
        start={async choice => {
          await api.continueReceive(choice);
          setChosen(true);
        }}
      />
    );
  } else if (chosen || (status && status.state !== 'running')) {
    step = 2;
    page = <RestoreRun fromPc info={status?.incoming ?? null} onExit={props.onExit} />;
  } else {
    const waiting = status?.receiving;
    page = (
      <Step
        title={waiting?.connected ? 'The old PC is connected' : 'Waiting for the old PC'}
        lead={waiting?.connected
          ? 'It is counting what it will send, which can take a few minutes. Then you choose here what to put back.'
          : 'On the old PC, choose Back up this PC, and at the destination step choose Another PC.'}
        actions={cancel}
      >
        <div className="columns">
          <fieldset className="panel">
            <legend>Type this code on the old PC</legend>
            <p className="code-display" role="status">
              {waiting ? spaced(waiting.code) : 'Getting ready'}
            </p>
            <p className="hint">
              The code works once. After three wrong tries this PC stops waiting and you start again.
            </p>
          </fieldset>
          <fieldset className="panel">
            <legend>If the old PC does not find this one</legend>
            <p className="hint">Enter one of these addresses there:</p>
            <ul className="rows">
              {waiting?.addresses.map(address => (
                <li key={address}>
                  <span className="path">{address}</span>
                </li>
              ))}
            </ul>
            <Note>
              If Windows asks whether to allow Migrasoft on your network, choose Allow for private
              networks. Without it the old PC cannot reach this one.
            </Note>
          </fieldset>
        </div>
      </Step>
    );
  }
  return (
    <>
      <Steps names={RECEIVE_STEPS} current={step} />
      {page}
    </>
  );
}

function ChooseBackup(props: {
  onOpen: (opened: Opened) => void;
  onReceive: () => void;
  onExit: () => void;
}) {
  const found = useLoaded<Found[]>(() => api.findBackups(), []);
  const [folder, setFolder] = useState('');
  const [password, setPassword] = useState('');
  const [problem, setProblem] = useState('');
  const [busy, setBusy] = useState(false);
  // The first backup found is chosen until the user picks another.
  useEffect(() => {
    if (!folder && found.value?.length) setFolder(found.value[0].folder);
  }, [found.value, folder]);
  const chosen = found.value?.find(b => b.folder === folder);
  // A folder typed by hand may need a password; one from the list says whether it does.
  const needsPassword = chosen ? chosen.protected : folder.trim() !== '';
  const open = async () => {
    setProblem('');
    setBusy(true);
    try {
      const secret = password === '' ? null : password;
      const info = await api.openBackup(folder.trim(), secret);
      props.onOpen({ folder: folder.trim(), password: secret, info });
    } catch (failed) {
      setProblem(message(failed));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Step
      title="Which backup should be restored?"
      lead="Plug in the drive that holds the backup."
      actions={<>
        <button onClick={props.onExit}>Cancel</button>
        <button onClick={props.onReceive}>Receive from another PC</button>
        <button className="primary" disabled={!folder.trim() || busy} onClick={open}>
          {busy ? 'Opening…' : 'Open backup'}
        </button>
      </>}
    >
      <Problem>{found.error || problem}</Problem>
      <div className="columns">
        <fieldset className="panel">
          <legend>Backups found</legend>
          {!found.value && !found.error && <p className="hint">Looking on your drives…</p>}
          {found.value?.length === 0 && (
            <p className="hint">No backup was found at the top of a drive. Enter its folder on the right.</p>
          )}
          <ul className="choices scroll">
            {found.value?.map(backup => (
              <li key={backup.folder}>
                <label className="check">
                  <input
                    type="radio"
                    name="backup"
                    checked={folder === backup.folder}
                    onChange={() => setFolder(backup.folder)}
                  />
                  <span>
                    <strong>{backup.name}</strong>
                    <small>{backup.folder}</small>
                  </span>
                  <span className={backup.protected ? 'tag ok' : 'tag'}>
                    {backup.protected ? 'Protected' : 'Not protected'}
                  </span>
                </label>
              </li>
            ))}
          </ul>
        </fieldset>
        <fieldset className="panel">
          <legend>Open</legend>
          <div className="fields">
            <div className="add-row">
              <label className="grow field">
                Backup folder
                <input value={folder} placeholder="E:\Migrasoft Backup OLD-PC 2026-12-14" onChange={e => setFolder(e.target.value)} />
              </label>
              <Browse what="the backup" onPick={setFolder} onProblem={setProblem} />
            </div>
            {needsPassword && (
              <label>
                Password
                <input
                  type="password"
                  autoComplete="current-password"
                  value={password}
                  onChange={e => setPassword(e.target.value)}
                  onKeyDown={e => e.key === 'Enter' && open()}
                />
              </label>
            )}
          </div>
        </fieldset>
      </div>
    </Step>
  );
}

function Contents(props: {
  overview: Overview;
  info: BackupInfo;
  onBack: () => void;
  backLabel?: string;
  /** Starts the restore with what the user chose. */
  start: (choice: Choice) => Promise<void>;
}) {
  const { overview, info } = props;
  const allowed = overview.profiles.filter(p => p.current || overview.elevated);
  const mine = overview.profiles.find(p => p.current)?.path ?? '';
  const profilesInBackup = info.roots.filter(root => root.kind === 'profile').length;
  // Where a profile goes unless the user picks elsewhere: into the profile of
  // the same name on this PC; or, when it is the backup's only profile, into the
  // signed-in user's. Two profiles are never put into one, so a second profile
  // with no namesake here starts left out. Any other folder goes back where it was.
  const usual = (root: BackupInfo['roots'][number]): string | null => {
    if (root.kind !== 'profile') return root.origin;
    const namesake = allowed.find(p => p.name.toLowerCase() === root.label.toLowerCase());
    return namesake?.path ?? (profilesInBackup === 1 && mine ? mine : null);
  };
  const [targets, setTargets] = useState<(string | null)[]>(info.roots.map(usual));
  const [replace, setReplace] = useState(false);
  // Application data is put back over what a freshly installed application
  // made for itself, unless the user says otherwise: carrying it is the point.
  const [replaceData, setReplaceData] = useState(true);
  const carriesData = info.applications.some(app => app.data.length > 0 || app.registry.length > 0);
  const [settings, setSettings] = useState(info.settings !== null);
  const [elevating, setElevating] = useState('');
  // A profile in the backup whose namesake here belongs to someone else.
  const locked = !overview.elevated && info.roots.some(root =>
    root.kind === 'profile' && overview.profiles.some(p => !p.current && p.name.toLowerCase() === root.label.toLowerCase()));
  const elevate = async () => {
    setElevating('');
    try {
      if (!(await api.restartAsAdministrator())) {
        setElevating('Windows did not give administrator rights, so only your own profile can be restored into.');
      }
    } catch (failed) {
      setElevating(message(failed));
    }
  };
  const [problem, setProblem] = useState('');
  // A drive that something is put onto and that has less room than the backup
  // holds. This is said and not refused: a second run of an interrupted restore
  // needs far less room than the backup's size.
  // The backup does not say how large each part of it is, only the whole.
  const drives = useLoaded<Drive[]>(() => api.drives(), []);
  const goesTo = (drive: Drive) => targets.some(target =>
    target?.replace(/\//g, '\\').toLowerCase().startsWith(drive.root.toLowerCase()));
  const short = (drives.value ?? []).filter(drive => drive.free < info.bytes && goesTo(drive));
  const setTarget = (index: number, target: string | null) =>
    setTargets(now => now.map((t, i) => (i === index ? target : t)));
  const anything = targets.some(t => t !== null && t !== '') || settings;

  const start = async () => {
    setProblem('');
    try {
      await props.start({
        targets: targets.map(t => (t === '' ? null : t)),
        replace_existing: replace,
        replace_application_data: replaceData,
        settings,
      });
    } catch (failed) {
      setProblem(message(failed));
    }
  };

  return (
    <Step
      title="What should be put back?"
      lead={`Backup of ${info.computer}, made ${longDate(info.created * 1000)}.`}
      actions={<>
        <button onClick={props.onBack}>{props.backLabel ?? 'Back'}</button>
        <button className="primary" disabled={!anything} onClick={start}>
          Start restore
        </button>
      </>}
    >
      <Problem>{problem}</Problem>
      <div className="columns wide-first">
        <fieldset className="panel fill">
          <legend>Files</legend>
          <ul className="choices scroll">
            {info.roots.map((root, index) => {
              const on = targets[index] !== null;
              const id = `target-${index}`;
              return (
                <li key={index} className="target">
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={on}
                      onChange={e =>
                        setTarget(index, e.target.checked ? (usual(root) ?? mine) : null)
                      }
                    />
                    <span>
                      <strong id={`${id}-what`}>{root.label}</strong>
                      <small>
                        {root.kind === 'profile' ? 'Profile' : 'Folder'} from {root.origin}
                      </small>
                    </span>
                  </label>
                  {on && (
                    <div className="into">
                      <label htmlFor={id} id={`${id}-label`}>Put into</label>
                      {root.kind === 'profile' ? (
                        <select
                          id={id}
                          aria-labelledby={`${id}-label ${id}-what`}
                          value={targets[index] ?? ''}
                          onChange={e => setTarget(index, e.target.value)}
                        >
                          {allowed.map(profile => (
                            <option key={profile.sid} value={profile.path}>
                              {profile.name}
                              {profile.current ? ' (signed in now)' : ''}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <>
                          <input
                            id={id}
                            aria-labelledby={`${id}-label ${id}-what`}
                            value={targets[index] ?? ''}
                            onChange={e => setTarget(index, e.target.value)}
                          />
                          <Browse
                            what={`where to put ${root.label}`}
                            onPick={folder => setTarget(index, folder)}
                            onProblem={setProblem}
                          />
                        </>
                      )}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
          {locked && (
            <div className="inline-action">
              <p className="hint">
                {overview.can_elevate
                  ? "Putting files into another person's profile needs administrator rights. After the restart, open the backup again."
                  : "Putting files into another person's profile needs administrator rights. Sign in to Windows as an administrator and start Migrasoft there."}
              </p>
              {overview.can_elevate && <button onClick={elevate}>Restart as administrator</button>}
            </div>
          )}
          {short.length > 0 && (
            <Note tone="warning" announced>
              This backup holds {size(info.bytes)} in all.{' '}
              {short.map(drive => `Drive ${drive.root.slice(0, 2)} has ${size(drive.free)} free.`).join(' ')}{' '}
              If what goes there does not fit, the restore stops when the drive is full and keeps what it has
              put back.
            </Note>
          )}
          <Problem>{elevating}</Problem>
        </fieldset>
        <div className="stack">
          <fieldset className="panel">
            <legend>If a file is already there</legend>
            <label className="check">
              <input type="radio" name="existing" checked={!replace} onChange={() => setReplace(false)} />
              <span>
                <strong>Keep the file on this PC</strong>
              </span>
            </label>
            <label className="check">
              <input type="radio" name="existing" checked={replace} onChange={() => setReplace(true)} />
              <span>
                <strong>Replace it with the one from the backup</strong>
              </span>
            </label>
            {carriesData && (
              <label className="check">
                <input type="checkbox" checked={replaceData} onChange={e => setReplaceData(e.target.checked)} />
                <span>
                  <strong>Always put application data back</strong>
                  <small>Over the empty data an application made when installed here.</small>
                </span>
              </label>
            )}
          </fieldset>
          <fieldset className="panel">
            <legend>Also in this backup</legend>
            {info.settings !== null ? (
              <label className="check">
                <input type="checkbox" checked={settings} onChange={e => setSettings(e.target.checked)} />
                <span>
                  <strong>Apply Windows settings</strong>
                  <small>{count(info.settings, 'setting', 'settings')}, for the person signed in now.</small>
                </span>
              </label>
            ) : (
              <p className="hint">
                {info.settings_error
                  ? `The Windows settings in this backup cannot be applied: ${info.settings_error}.`
                  : 'No Windows settings.'}
              </p>
            )}
            <p className="hint">
              {info.applications.length > 0
                ? `${count(info.applications.length, 'application', 'applications')} listed. After the restore you will see which to install again.`
                : 'No application list.'}
            </p>
          </fieldset>
        </div>
      </div>
    </Step>
  );
}

function RestoreRun(props: { info: BackupInfo | null; fromPc?: boolean; onExit: () => void }) {
  const status = useJob(true);
  const [cancelling, setCancelling] = useState(false);
  if (!status || status.state === 'running') {
    return (
      <Step
        title="Restoring"
        lead={props.fromPc ? 'Keep both PCs on.' : 'Keep the drive plugged in.'}
        actions={
          <button
            disabled={cancelling}
            onClick={() => {
              setCancelling(true);
              void api.cancel();
            }}
          >
            {cancelling ? 'Stopping…' : 'Stop the restore'}
          </button>
        }
      >
        <Running status={status} verb="Restoring" />
      </Step>
    );
  }
  const done = <button className="primary" onClick={props.onExit}>Done</button>;
  if (status.state === 'done' && status.restore) {
    return (
      <Step title="The restore is complete" actions={done}>
        <RestoreResult result={status.restore} info={props.info} />
      </Step>
    );
  }
  return (
    <Step
      title={status.state === 'cancelled' ? 'The restore was stopped' : 'The restore did not finish'}
      lead={props.fromPc
        ? 'Files already restored stay where they are. To get the rest, start again on both PCs.'
        : 'Files already restored stay where they are. You can run the restore again.'}
      actions={done}
    >
      <Problem>{status.message}</Problem>
    </Step>
  );
}

function settingsSummary(settings: CarriedSettings): string {
  switch (settings.status) {
    case 'applied':
      return `${count(settings.changed.length, 'setting', 'settings')} changed. Some take effect after you sign out.`;
    case 'no_changes':
      // Nothing was written: because nothing differed, or because a check before writing failed.
      return settings.detail ? `Not applied. ${settings.detail}` : 'Already the same as on the old PC.';
    case 'rolled_back':
      return `Not applied, and this PC's settings are as they were. ${settings.detail}`;
    case 'recovery_required':
      return `Stopped part-way: some settings may have changed and others not. Check the ones listed to check. ${settings.detail}`;
  }
}

const longDate = (when: Date | number) => new Date(when).toLocaleDateString('en-US', { dateStyle: 'long' });

/** What a finished restore did, in the words the screen and the saved report share. */
function restoreFacts(result: RestoreDone): [label: string, value: string][] {
  const { report, settings, settings_error: settingsError } = result;
  const facts: [string, string][] = [['Restored', `${count(report.files, 'file', 'files')}, ${size(report.bytes)}`]];
  if (report.kept > 0) facts.push(['Left as they were', `${count(report.kept, 'file', 'files')} already on this PC`]);
  if (settings) facts.push(['Windows settings', settingsSummary(settings)]);
  if (settingsError) facts.push(['Windows settings', `Not applied. ${settingsError}`]);
  // A desktop picture that was set is there to see; one that was not needs saying.
  if (result.desktop_picture_error) facts.push(['Desktop picture', `Not set. ${result.desktop_picture_error}`]);
  const registry = result.application_settings;
  if (registry) {
    // What was written, not what the backup held: the two differ when values
    // were kept or could not be written.
    const parts = [registry.written > 0
      ? `${count(registry.written, 'registry value', 'registry values')} put back.`
      : 'No registry value was put back.'];
    if (registry.kept > 0) parts.push(`${count(registry.kept, 'value', 'values')} already here ${registry.kept === 1 ? 'was' : 'were'} kept.`);
    if (registry.failed > 0) parts.push(`${count(registry.failed, 'value', 'values')} could not be written.`);
    facts.push(['Application settings', parts.join(' ')]);
  }
  if (result.application_settings_note) {
    facts.push(['Application settings', `Registry settings not put back. ${result.application_settings_note}`]);
  }
  return facts;
}

/** True if the backup holds something of the application's: data folders, or settings from the registry. */
const hasData = (app: Application) => app.data.length > 0 || app.registry.length > 0;

/** The settings that a restore which stopped part-way may or may not have changed. */
const toCheck = (settings: CarriedSettings | null) =>
  settings?.status === 'recovery_required' ? settings.changed : [];

function nothingToInstall(listed: boolean): string {
  return listed
    ? "Every application in the backup's list is already installed here."
    : 'This backup has no list of applications.';
}

function skippedAtBackup(skipped: number): string {
  return `${count(skipped, 'item was', 'items were')} skipped when the backup was made, so ${skipped === 1 ? 'it is' : 'they are'} not in it.`;
}

/** The result as plain text, for the file that outlives the window. */
function reportText(result: RestoreDone, info: BackupInfo | null): string {
  const { report, settings, reinstall, applications_listed: listed } = result;
  const lines = ['Migrasoft restore report', longDate(Date.now()), ''];
  if (info) lines.push(`Backup of ${info.computer}, made ${longDate(info.created * 1000)}.`, '');
  for (const [label, value] of restoreFacts(result)) lines.push(`${label}: ${value}`);
  lines.push('', 'Applications to install again');
  if (reinstall.length === 0) lines.push(nothingToInstall(listed));
  for (const app of reinstall) {
    lines.push(`- ${app.name} ${app.version} (${hasData(app) ? 'data in the backup' : 'no data in the backup'})`);
  }
  const byHand = settings?.by_hand ?? [];
  if (byHand.length > 0) {
    lines.push('', 'Settings to set by hand');
    for (const item of byHand) lines.push(`- ${item.label} (old PC: ${item.value})`);
  }
  if (toCheck(settings).length > 0) {
    lines.push('', 'Settings to check');
    for (const item of toCheck(settings)) lines.push(`- ${item.label} (this PC had: ${item.before}, old PC: ${item.after})`);
  }
  if (report.skipped > 0) {
    lines.push('', `${count(report.skipped, 'item was', 'items were')} not restored`);
    for (const item of report.skipped_listed) {
      const root = info?.roots[item.root]?.label;
      lines.push(`- ${root ? `${root}\\` : ''}${item.path}: ${item.reason}`);
    }
    if (report.skipped > report.skipped_listed.length) {
      lines.push(`The first ${report.skipped_listed.length.toLocaleString('en-US')} are listed.`);
    }
  }
  if (report.backup.skipped > 0) lines.push('', skippedAtBackup(report.backup.skipped));
  return lines.join('\n') + '\n';
}

function RestoreResult(props: { result: RestoreDone; info: BackupInfo | null }) {
  const { report, settings, reinstall, applications_listed: listed } = props.result;
  const byHand = settings?.by_hand ?? [];
  const roots = props.info?.roots.map(root => root.label) ?? [];
  // The result is gone when the window closes, so it is saved where the user
  // will find it: once, even when React runs effects twice in development.
  const [saved, setSaved] = useState('');
  const [notSaved, setNotSaved] = useState('');
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    api.saveReport(reportText(props.result, props.info)).then(
      file => setSaved(`Saved as ${file}`),
      failed => setNotSaved(`This report could not be saved on your desktop. ${message(failed)}`),
    );
  }, []);
  return (
    <div className="columns wide-first">
      <div className="stack">
        <dl className="facts">
          {restoreFacts(props.result).map(([label, value], index) => (
            <Fact key={index} label={label}>{value}</Fact>
          ))}
          {saved && <Fact label="This report">{saved}</Fact>}
        </dl>
        <Problem>{notSaved}</Problem>
        <SkippedList total={report.skipped} listed={report.skipped_listed} roots={roots} />
        {report.backup.skipped > 0 && <Note>{skippedAtBackup(report.backup.skipped)}</Note>}
        {toCheck(settings).length > 0 && (
          <details className="skipped" open>
            <summary>{count(toCheck(settings).length, 'setting', 'settings')} to check</summary>
            <ul className="rows scroll">
              {toCheck(settings).map(item => (
                <li key={item.id}>
                  <span>{item.label}</span>
                  <span className="tag">This PC had: {item.before} · Old PC: {item.after}</span>
                </li>
              ))}
            </ul>
          </details>
        )}
        {byHand.length > 0 && (
          <details className="skipped">
            <summary>{count(byHand.length, 'setting', 'settings')} to set by hand</summary>
            <ul className="rows scroll">
              {byHand.map(item => (
                <li key={item.label}>
                  <span>{item.label}</span>
                  <span className="tag">Old PC: {item.value}</span>
                </li>
              ))}
            </ul>
          </details>
        )}
      </div>
      <fieldset className="panel fill">
        <legend>Applications to install again</legend>
        {reinstall.length === 0 ? (
          <p className="hint">{nothingToInstall(listed)}</p>
        ) : (
          <ul className="rows scroll">
            {reinstall.map(app => (
              <li key={app.name}>
                <span>
                  <strong>{app.name}</strong> {app.version}
                </span>
                <span className={hasData(app) ? 'tag ok' : 'tag'}>
                  {hasData(app) ? 'Data in the backup' : 'No data'}
                </span>
              </li>
            ))}
          </ul>
        )}
      </fieldset>
    </div>
  );
}
