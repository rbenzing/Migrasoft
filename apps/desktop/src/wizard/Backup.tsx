// Back up this PC: profiles and folders, applications, settings, destination, go.
import React, { useEffect, useMemo, useState } from 'react';
import {
  api, count, folderPath, message, size,
  type Application, type ApplicationList, type Drive, type Overview, type SettingRow,
} from './api';
import { Fact, Note, Problem, Running, SkippedList, Step, Steps, useJob, useLoaded } from './common';

const STEPS = ['Profiles', 'Applications', 'Settings', 'Destination', 'Back up'];

/** Everything the user has chosen so far. */
interface Choices {
  profiles: string[];
  folders: string[];
  applications: string[] | null;
  otherData: string[];
  settings: boolean;
  drive: string;
  protect: boolean;
  password: string;
  confirm: string;
}

export function Backup(props: { overview: Overview; onExit: () => void }) {
  const { overview } = props;
  const [step, setStep] = useState(0);
  const [choices, setChoices] = useState<Choices>({
    profiles: overview.profiles.filter(p => p.current).map(p => p.path),
    folders: [],
    applications: null,
    otherData: [],
    settings: true,
    drive: '',
    protect: true,
    password: '',
    confirm: '',
  });
  const set = (change: Partial<Choices>) => setChoices(now => ({ ...now, ...change }));
  const [started, setStarted] = useState(false);
  const [problem, setProblem] = useState('');

  const apps = useLoaded<ApplicationList>(
    () => api.applications(choices.profiles),
    [choices.profiles.join('|')],
  );
  const settings = useLoaded<SettingRow[]>(() => api.settings(), []);
  const drives = useLoaded<Drive[]>(() => api.drives(), [step === 3]);

  // Until the user changes the list, every application is selected.
  const selected = useMemo(
    () => new Set(choices.applications ?? apps.value?.applications.map(a => a.name) ?? []),
    [choices.applications, apps.value],
  );
  const chosenApplications = (): Application[] =>
    apps.value?.applications.filter(a => selected.has(a.name)) ?? [];

  const start = async () => {
    setProblem('');
    try {
      await api.startBackup({
        profiles: choices.profiles,
        folders: choices.folders,
        applications: chosenApplications(),
        other_data: (apps.value?.other ?? []).filter(f => choices.otherData.includes(folderPath(f))),
        settings: choices.settings,
        destination: choices.drive,
        password: choices.protect ? choices.password : null,
      });
      setStarted(true);
      setStep(4);
    } catch (failed) {
      setProblem(message(failed));
    }
  };

  const back = <button onClick={() => setStep(step - 1)}>Back</button>;
  const next = (enabled: boolean) => (
    <button className="primary" disabled={!enabled} onClick={() => setStep(step + 1)}>
      Next
    </button>
  );

  let page: React.ReactNode;
  if (step === 0) {
    page = (
      <Step
        title="Whose files should be carried?"
        lead="Each profile is a person's Desktop, Documents, Pictures and other folders."
        actions={<>
          <button onClick={props.onExit}>Cancel</button>
          {next(choices.profiles.length + choices.folders.length > 0)}
        </>}
      >
        <ProfilesStep overview={overview} choices={choices} set={set} />
      </Step>
    );
  } else if (step === 1) {
    page = (
      <Step
        title="Which applications should be preserved?"
        lead="Programs themselves cannot be moved. Migrasoft carries each application's data and lists what to install again on the new PC."
        actions={<>{back}{next(true)}</>}
      >
        <Problem>{apps.error}</Problem>
        {!apps.value && !apps.error && <p className="hint">Looking for installed applications…</p>}
        {apps.value && (
          <ApplicationsStep
            list={apps.value}
            selected={selected}
            otherData={choices.otherData}
            onSelect={names => set({ applications: names })}
            onOther={otherData => set({ otherData })}
          />
        )}
      </Step>
    );
  } else if (step === 2) {
    const rows = settings.value ?? [];
    const applied = rows.filter(r => r.applied).length;
    page = (
      <Step
        title="Carry your Windows settings?"
        lead="These are the settings of the person signed in now."
        actions={<>{back}{next(true)}</>}
      >
        <Problem>{settings.error}</Problem>
        <label className="check big">
          <input
            type="checkbox"
            checked={choices.settings}
            onChange={e => set({ settings: e.target.checked })}
          />
          <span>
            <strong>Carry Windows settings</strong>
            <small>
              {rows.length === 0
                ? 'Reading the settings…'
                : `${count(rows.length, 'setting', 'settings')}: ${applied} set for you on the new PC, ${rows.length - applied} listed for you to set by hand.`}
            </small>
          </span>
        </label>
        {rows.length > 0 && (
          <div className="panel scroll">
            <ul className="rows">
              {rows.map(row => (
                <li key={row.label}>
                  <span>{row.label}</span>
                  <span className={row.applied ? 'tag ok' : 'tag'}>
                    {row.applied ? 'Set for you' : 'By hand'}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </Step>
    );
  } else if (step === 3) {
    const passwordProblem = !choices.protect
      ? ''
      : choices.password.length === 0
        ? 'Enter a password.'
        : choices.password !== choices.confirm
          ? 'The two passwords are not the same.'
          : '';
    page = (
      <Step
        title="Where should the backup go?"
        lead="Close your other applications first: a file that is open in another program is skipped."
        actions={<>
          {back}
          <button
            className="primary"
            disabled={!choices.drive || passwordProblem !== ''}
            onClick={start}
          >
            Start backup
          </button>
        </>}
      >
        <Problem>{drives.error || problem}</Problem>
        <DestinationStep drives={drives.value} choices={choices} set={set} problem={passwordProblem} />
      </Step>
    );
  } else {
    page = <BackupRun started={started} profiles={overview} choices={choices} onExit={props.onExit} />;
  }

  return (
    <>
      <Steps names={STEPS} current={step} />
      {page}
    </>
  );
}

function ProfilesStep(props: {
  overview: Overview;
  choices: Choices;
  set: (change: Partial<Choices>) => void;
}) {
  const { overview, choices, set } = props;
  const [folder, setFolder] = useState('');
  const [problem, setProblem] = useState('');
  const others = overview.profiles.some(p => !p.current);
  const toggle = (path: string, on: boolean) =>
    set({ profiles: on ? [...choices.profiles, path] : choices.profiles.filter(p => p !== path) });
  const add = () => {
    const path = folder.trim();
    if (path && !choices.folders.includes(path)) set({ folders: [...choices.folders, path] });
    setFolder('');
  };
  const elevate = async () => {
    setProblem('');
    try {
      if (!(await api.restartAsAdministrator())) {
        setProblem('Windows did not give administrator rights, so only your own profile can be chosen.');
      }
    } catch (failed) {
      setProblem(message(failed));
    }
  };
  return (
    <div className="columns">
      <fieldset className="panel">
        <legend>Profiles on {overview.computer}</legend>
        <ul className="choices">
          {overview.profiles.map(profile => {
            const allowed = profile.current || overview.elevated;
            return (
              <li key={profile.sid}>
                <label className="check">
                  <input
                    type="checkbox"
                    disabled={!allowed}
                    checked={choices.profiles.includes(profile.path)}
                    onChange={e => toggle(profile.path, e.target.checked)}
                  />
                  <span>
                    <strong>{profile.name}</strong>
                    <small>
                      {profile.path}
                      {profile.current ? ' · signed in now' : ''}
                    </small>
                  </span>
                </label>
              </li>
            );
          })}
        </ul>
        {others && !overview.elevated && (
          <div className="inline-action">
            <p className="hint">Other people's profiles need administrator rights.</p>
            <button onClick={elevate}>Restart as administrator</button>
          </div>
        )}
        <Problem>{problem}</Problem>
      </fieldset>
      <fieldset className="panel">
        <legend>Other folders</legend>
        <p className="hint">Add any folder outside the profiles, such as D:\Projects.</p>
        <div className="add-row">
          <label className="grow">
            <span className="visually-hidden">Folder to add</span>
            <input
              value={folder}
              placeholder="D:\Projects"
              onChange={e => setFolder(e.target.value)}
              onKeyDown={e => e.key === 'Enter' && add()}
            />
          </label>
          <button onClick={add} disabled={!folder.trim()}>
            Add folder
          </button>
        </div>
        <ul className="rows">
          {choices.folders.map(path => (
            <li key={path}>
              <span className="path">{path}</span>
              <button
                className="quiet"
                aria-label={`Remove ${path}`}
                onClick={() => set({ folders: choices.folders.filter(f => f !== path) })}
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      </fieldset>
    </div>
  );
}

function ApplicationsStep(props: {
  list: ApplicationList;
  selected: Set<string>;
  otherData: string[];
  onSelect: (names: string[]) => void;
  onOther: (folders: string[]) => void;
}) {
  const { list, selected } = props;
  const all = list.applications.map(a => a.name);
  const withData = list.applications.filter(a => a.data.length > 0).length;
  const toggle = (name: string, on: boolean) =>
    props.onSelect(on ? [...selected, name] : [...selected].filter(n => n !== name));
  return (
    <div className="columns wide-first">
      <fieldset className="panel fill">
        <legend>
          {count(all.length, 'application', 'applications')} · data found for {withData}
        </legend>
        <div className="inline-action">
          <button className="quiet" onClick={() => props.onSelect(all)}>Select all</button>
          <button className="quiet" onClick={() => props.onSelect([])}>Select none</button>
        </div>
        <ul className="choices scroll">
          {list.applications.map(app => (
            <li key={app.name}>
              <label className="check">
                <input
                  type="checkbox"
                  checked={selected.has(app.name)}
                  onChange={e => toggle(app.name, e.target.checked)}
                />
                <span>
                  <strong>{app.name}</strong>
                  <small>
                    {app.data.length > 0
                      ? app.data.map(d => folderPath(d.slice(1))).join(', ')
                      : 'No data found: listed to install again'}
                  </small>
                </span>
                <span className={app.data.length > 0 ? 'tag ok' : 'tag'}>
                  {app.data.length > 0 ? 'Data carried' : 'Reinstall only'}
                </span>
              </label>
            </li>
          ))}
        </ul>
      </fieldset>
      <div className="stack">
        <Note>
          Saved passwords and sign-ins in Chrome, Edge and similar browsers are locked to this PC and
          will not open on the new one. Bookmarks, history and settings carry over. Use the browser's
          own sync or password export for the rest.
        </Note>
        {list.other.length > 0 && (
          <fieldset className="panel fill">
            <legend>Other application data</legend>
            <p className="hint">Folders that belong to none of the applications listed. Tick any you need.</p>
            <ul className="choices scroll">
              {list.other.map(folder => {
                const path = folderPath(folder);
                return (
                  <li key={path}>
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={props.otherData.includes(path)}
                        onChange={e =>
                          props.onOther(
                            e.target.checked
                              ? [...props.otherData, path]
                              : props.otherData.filter(p => p !== path),
                          )
                        }
                      />
                      <span className="path">{folderPath(folder.slice(1))}</span>
                    </label>
                  </li>
                );
              })}
            </ul>
          </fieldset>
        )}
      </div>
    </div>
  );
}

function DestinationStep(props: {
  drives: Drive[] | null;
  choices: Choices;
  set: (change: Partial<Choices>) => void;
  problem: string;
}) {
  const { drives, choices, set } = props;
  // Offer removable drives first: that is where a backup usually goes.
  const ordered = [...(drives ?? [])].sort((a, b) => Number(b.removable) - Number(a.removable));
  return (
    <div className="columns">
      <fieldset className="panel">
        <legend>Drive</legend>
        {!drives && <p className="hint">Looking for drives…</p>}
        {drives && drives.length === 0 && <p className="hint">No drive is ready. Plug one in and go back a step.</p>}
        <ul className="choices">
          {ordered.map(drive => (
            <li key={drive.root}>
              <label className="check">
                <input
                  type="radio"
                  name="drive"
                  checked={choices.drive === drive.root}
                  onChange={() => set({ drive: drive.root })}
                />
                <span>
                  <strong>
                    {drive.label || (drive.removable ? 'Removable drive' : 'Local drive')} ({drive.root.slice(0, 2)})
                  </strong>
                  <small>
                    {size(drive.free)} free of {size(drive.total)}
                  </small>
                </span>
                {drive.removable && <span className="tag ok">Removable</span>}
              </label>
            </li>
          ))}
        </ul>
      </fieldset>
      <fieldset className="panel">
        <legend>Password</legend>
        <label className="check">
          <input
            type="checkbox"
            checked={choices.protect}
            onChange={e => set({ protect: e.target.checked })}
          />
          <span>
            <strong>Protect the backup with a password</strong>
            <small>The backup is encrypted. Without the password it cannot be opened, by anyone.</small>
          </span>
        </label>
        {choices.protect ? (
          <div className="fields">
            <label>
              Password
              <input
                type="password"
                autoComplete="new-password"
                value={choices.password}
                onChange={e => set({ password: e.target.value })}
              />
            </label>
            <label>
              Password again
              <input
                type="password"
                autoComplete="new-password"
                value={choices.confirm}
                onChange={e => set({ confirm: e.target.value })}
              />
            </label>
            {choices.password.length > 0 && props.problem && <p className="hint">{props.problem}</p>}
          </div>
        ) : (
          <Note tone="warning">
            Without a password, anyone who has this drive can read everything in the backup.
          </Note>
        )}
      </fieldset>
    </div>
  );
}

function BackupRun(props: {
  started: boolean;
  profiles: Overview;
  choices: Choices;
  onExit: () => void;
}) {
  const status = useJob(props.started);
  const [cancelling, setCancelling] = useState(false);
  useEffect(() => {
    if (status && status.state !== 'running') setCancelling(false);
  }, [status]);
  const roots = [
    ...props.profiles.profiles.filter(p => props.choices.profiles.includes(p.path)).map(p => p.name),
    ...props.choices.folders,
  ];

  if (!status || status.state === 'running') {
    return (
      <Step
        title="Backing up"
        lead="Keep the drive plugged in. You can keep using the PC."
        actions={
          <button
            disabled={cancelling}
            onClick={() => {
              setCancelling(true);
              void api.cancel();
            }}
          >
            {cancelling ? 'Stopping…' : 'Stop the backup'}
          </button>
        }
      >
        <Running status={status} verb="Backing up" />
      </Step>
    );
  }
  const done = <button className="primary" onClick={props.onExit}>Done</button>;
  if (status.state === 'done' && status.backup) {
    const { folder, totals } = status.backup;
    return (
      <Step
        title="The backup is complete"
        lead="Take the drive to the new PC, open Migrasoft there and choose Restore."
        actions={done}
      >
        <dl className="facts">
          <Fact label="Saved to">{folder}</Fact>
          <Fact label="Carried">
            {count(totals.files, 'file', 'files')} in {count(totals.directories, 'folder', 'folders')}, {size(totals.bytes)}
          </Fact>
          <Fact label="Protection">
            {status.backup.protected ? 'Encrypted with your password' : 'Not encrypted'}
          </Fact>
        </dl>
        <SkippedList total={totals.skipped} listed={totals.skipped_listed} roots={roots} />
      </Step>
    );
  }
  return (
    <Step
      title={status.state === 'cancelled' ? 'The backup was stopped' : 'The backup did not finish'}
      lead="Nothing was left on the drive."
      actions={done}
    >
      <Problem>{status.message}</Problem>
    </Step>
  );
}
