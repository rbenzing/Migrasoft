// Back up this PC: profiles and folders, applications, settings, destination, go.
import React, { useEffect, useMemo, useState } from 'react';
import {
  api, count, folderPath, longDate, message, size, skippedLines,
  type Application, type ApplicationList, type BackupDone, type Drive, type FoundPc, type Overview,
  type SettingRow,
} from './api';
import {
  Browse, Fact, Note, Problem, Running, SkippedList, Step, Steps, Unfinished, useJob, useLoaded, useSavedReport,
} from './common';

const STEPS = ['Profiles', 'Applications', 'Settings', 'Destination', 'Back up'];
/** The shortest password a backup may be protected with; the app refuses a shorter one. */
const MIN_PASSWORD = 8;

/** Everything the user has chosen so far. */
interface Choices {
  profiles: string[];
  folders: string[];
  applications: string[] | null;
  otherData: string[];
  settings: boolean;
  /** Onto a drive, or straight to another PC. */
  where: 'drive' | 'pc';
  pcAddress: string;
  code: string;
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
    where: 'drive',
    pcAddress: '',
    code: '',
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
    const toPc = choices.where === 'pc';
    const request = {
      profiles: choices.profiles,
      folders: choices.folders,
      applications: chosenApplications(),
      other_data: (apps.value?.other ?? []).filter(f => choices.otherData.includes(folderPath(f))),
      // Settings that could not be read cannot be carried.
      settings: choices.settings && settings.value !== null,
      destination: toPc ? '' : choices.drive,
      password: !toPc && choices.protect ? choices.password : null,
    };
    try {
      if (toPc) await api.startSend(request, choices.pcAddress, choices.code);
      else await api.startBackup(request);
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
        actions={<>{back}{next(apps.value !== null || apps.error !== '')}</>}
      >
        <Problem>{apps.error}</Problem>
        {apps.error && (
          <p className="hint">
            Without the list, no application data is carried and nothing is listed to install again.
            Go back a step and forward again to retry.
          </p>
        )}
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
    // Known once the settings have been read, or have failed to be.
    const known = settings.value !== null || settings.error !== '';
    const readable = rows.length > 0;
    const summary = settings.error
      ? 'The settings could not be read, so they are not carried.'
      : settings.value === null
        ? 'Reading the settings…'
        : rows.length === 0
          ? 'No settings could be read on this PC.'
          : `${count(rows.length, 'setting', 'settings')}: ${applied} set for you on the new PC, ${rows.length - applied} listed for you to set by hand.`;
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
            disabled={known && !readable}
            checked={choices.settings && (!known || readable)}
            onChange={e => set({ settings: e.target.checked })}
          />
          <span>
            <strong>Carry Windows settings</strong>
            <small>{summary}</small>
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
        : [...choices.password].length < MIN_PASSWORD
          ? `Use at least ${MIN_PASSWORD} characters.`
          : choices.password !== choices.confirm
          ? 'The two passwords are not the same.'
          : '';
    const ready = choices.where === 'pc'
      ? choices.pcAddress.trim() !== '' && codeDigits(choices.code).length === 8
      : choices.drive !== '' && passwordProblem === '';
    page = (
      <Step
        title="Where should the backup go?"
        lead={overview.elevated
          ? 'Files that are open in other programs are read from a Windows snapshot, so they are included. That works for folders on built-in drives, not on a USB stick or a network drive.'
          : 'Close your other applications first: a file that is open in another program is skipped. To include open files, start Migrasoft as administrator.'}
        actions={<>
          {back}
          <button className="primary" disabled={!ready} onClick={start}>
            {choices.where === 'pc' ? 'Start sending' : 'Start backup'}
          </button>
        </>}
      >
        <Problem>{drives.error || problem}</Problem>
        <div className="segmented" role="radiogroup" aria-label="Destination">
          <label>
            <input type="radio" name="where" checked={choices.where === 'drive'} onChange={() => set({ where: 'drive' })} />
            A drive
          </label>
          <label>
            <input type="radio" name="where" checked={choices.where === 'pc'} onChange={() => set({ where: 'pc' })} />
            Another PC
          </label>
        </div>
        {choices.where === 'drive' ? (
          <DestinationStep drives={drives.value} choices={choices} set={set} problem={passwordProblem} />
        ) : (
          <AnotherPc choices={choices} set={set} />
        )}
      </Step>
    );
  } else {
    page = (
      <BackupRun
        started={started}
        toPc={choices.where === 'pc'}
        onExit={props.onExit}
        onBack={() => {
          setStarted(false);
          setStep(3);
        }}
      />
    );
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
  const addFolder = (path: string) => {
    if (path && !choices.folders.includes(path)) set({ folders: [...choices.folders, path] });
  };
  const add = () => {
    addFolder(folder.trim());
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
        {others && !overview.elevated && overview.can_elevate && (
          <div className="inline-action">
            <p className="hint">Other people's profiles need administrator rights.</p>
            <button onClick={elevate}>Restart as administrator</button>
          </div>
        )}
        {others && !overview.elevated && !overview.can_elevate && (
          <p className="hint">
            Other people's profiles need administrator rights. Sign in to Windows as an
            administrator and start Migrasoft there.
          </p>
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
          <Browse what="a folder to back up" onPick={addFolder} onProblem={setProblem} />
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
  // What is carried for an application: its data folders, and its settings in the registry.
  const carried = (app: Application) => [
    ...app.data.map(folder => folderPath(folder.slice(1))),
    ...(app.registry.length > 0 ? ['settings in the registry'] : []),
  ];
  const withData = list.applications.filter(a => carried(a).length > 0).length;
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
                  <small>{carried(app).join(', ') || 'No data found: listed to install again'}</small>
                </span>
                <span className={carried(app).length > 0 ? 'tag ok' : 'tag'}>
                  {carried(app).length > 0 ? 'Data carried' : 'Reinstall only'}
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
                    {drive.label || (drive.removable ? 'Removable drive' : 'Drive')} ({drive.root.slice(0, 2)})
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

/** What happened to files that other programs had open. */
function filesInUse(done: BackupDone): string {
  if (done.snapshot) {
    // The note names any folder whose drive could not be snapshotted.
    const except = done.snapshot_note ? ` ${done.snapshot_note}` : '';
    return `Read from a Windows snapshot, so files open in other programs are included.${except}`;
  }
  const why = done.snapshot_note ? ` (${done.snapshot_note.replace(/\.$/, '')})` : '';
  return done.totals.skipped > 0
    ? `Not read from a Windows snapshot${why}. A file that was open in another program is in the skipped list below.`
    : `Not read from a Windows snapshot${why}. No file had to be skipped.`;
}

/** The digits of a code as typed, without the spaces or dashes people add. */
/** What a finished backup made, in the words the screen and the saved report share. */
function backupFacts(done: BackupDone): [label: string, value: string][] {
  const { totals } = done;
  const facts: [string, string][] = [
    done.sent_to ? ['Sent to', done.sent_to] : ['Saved to', done.folder],
    ['Carried', `${count(totals.files, 'file', 'files')} in ${count(totals.directories, 'folder', 'folders')}, ${size(totals.bytes)}`],
  ];
  // A backup sent to another PC is encrypted on the way and checked as it arrives there.
  if (!done.sent_to) {
    facts.push(
      ['Protection', done.protected ? 'Encrypted with your password' : 'Not encrypted'],
      ['Checked', done.checked
        ? 'Read back from the drive and found whole.'
        : 'Not checked: you skipped the check. A fault in the drive would only show on the new PC.'],
    );
  }
  facts.push(['Files in use', filesInUse(done)]);
  if (done.settings_left_out.length > 0) {
    facts.push(['Application settings',
      `Not in the backup: the registry settings in ${done.settings_left_out.join(', ')} could not be read when it was made.`]);
  }
  return facts;
}

/** The result as plain text, for the file that outlives the window. */
function reportText(done: BackupDone): string {
  const lines = ['Migrasoft backup report', longDate(Date.now()), ''];
  for (const [label, value] of backupFacts(done)) lines.push(`${label}: ${value}`);
  lines.push(...skippedLines(
    `${count(done.totals.skipped, 'item was', 'items were')} skipped`,
    done.totals.skipped, done.totals.skipped_listed, done.roots,
  ));
  return lines.join('\n') + '\n';
}

function BackupResult(props: { done: BackupDone }) {
  const { done } = props;
  const { saved, notSaved } = useSavedReport(reportText(done));
  return (
    <>
      <dl className="facts">
        {backupFacts(done).map(([label, value]) => <Fact key={label} label={label}>{value}</Fact>)}
        {saved && <Fact label="This report">{saved}</Fact>}
      </dl>
      <Problem>{notSaved}</Problem>
      <SkippedList total={done.totals.skipped} listed={done.totals.skipped_listed} roots={done.roots} />
    </>
  );
}

function codeDigits(typed: string): string {
  return typed.replace(/[\s-]/g, '');
}

function AnotherPc(props: { choices: Choices; set: (change: Partial<Choices>) => void }) {
  const { choices, set } = props;
  const [search, setSearch] = useState(0);
  const found = useLoaded<FoundPc[]>(() => api.findPcs(), [search]);
  // The first PC found is chosen until the user picks or types another.
  useEffect(() => {
    if (!choices.pcAddress && found.value?.length) set({ pcAddress: found.value[0].address });
    // Only when a search ends.
  }, [found.value]);
  const digits = codeDigits(choices.code);
  return (
    <div className="columns">
      <fieldset className="panel">
        <legend>The new PC</legend>
        <p className="hint">
          On the new PC, open Migrasoft and choose Restore to this PC, then Receive from another PC.
          Put both PCs on the same network, or join them with Ethernet, Thunderbolt, USB4 or a USB
          transfer cable. An ordinary USB-C cable does not connect two PCs.
        </p>
        <Problem>{found.error}</Problem>
        {!found.value && !found.error && <p className="hint">Looking for the new PC…</p>}
        {found.value?.length === 0 && (
          <p className="hint">No PC is waiting yet. Enter the address it shows, or look again.</p>
        )}
        <ul className="choices">
          {found.value?.map(pc => (
            <li key={pc.address}>
              <label className="check">
                <input
                  type="radio"
                  name="pc"
                  checked={choices.pcAddress === pc.address}
                  onChange={() => set({ pcAddress: pc.address })}
                />
                <span>
                  <strong>{pc.name}</strong>
                  <small>{pc.address}</small>
                </span>
              </label>
            </li>
          ))}
        </ul>
        <div className="add-row">
          <label className="grow field">
            Address of the new PC
            <input
              value={choices.pcAddress}
              placeholder="192.168.1.20"
              onChange={e => set({ pcAddress: e.target.value })}
            />
          </label>
          <button onClick={() => setSearch(search + 1)}>Look again</button>
        </div>
      </fieldset>
      <fieldset className="panel">
        <legend>Code</legend>
        <div className="fields">
          <label>
            Code shown on the new PC
            <input
              className="code-input"
              inputMode="numeric"
              autoComplete="off"
              value={choices.code}
              placeholder="1234 5678"
              onChange={e => set({ code: e.target.value })}
            />
          </label>
          {digits.length > 0 && digits.length !== 8 && <p className="hint">The code is eight digits.</p>}
        </div>
        <Note>
          The backup is sent encrypted with a key made from the code. It goes only to the PC that
          shows this code, and nothing is stored on the way.
        </Note>
      </fieldset>
    </div>
  );
}

function BackupRun(props: {
  started: boolean;
  toPc: boolean;
  onExit: () => void;
  /** Back to the destination step with every choice kept, to try again. */
  onBack: () => void;
}) {
  const status = useJob(props.started);
  const [cancelling, setCancelling] = useState(false);
  useEffect(() => {
    if (status && status.state !== 'running') setCancelling(false);
  }, [status]);
  const toPc = props.toPc;
  // Stopping while the backup is checked skips the check; the button says so,
  // and is ready again when the check begins.
  const checking = status?.state === 'running' && status.checking;
  useEffect(() => setCancelling(false), [checking]);
  if (checking) {
    return (
      <Step
        title="Checking the backup"
        lead="The backup is written. It is now read back from the drive to make sure all of it is there. Keep the drive plugged in."
        actions={
          <button
            disabled={cancelling}
            onClick={() => {
              setCancelling(true);
              void api.cancel();
            }}
          >
            {cancelling ? 'Skipping…' : 'Skip the check'}
          </button>
        }
      >
        <Running status={status} verb="Checking" />
      </Step>
    );
  }
  if (!status || status.state === 'running') {
    return (
      <Step
        title={toPc ? 'Sending' : 'Backing up'}
        lead={toPc
          ? 'Keep both PCs on. If this pauses near the start, the new PC is waiting for you to choose what to put back.'
          : 'Keep the drive plugged in. You can keep using the PC.'}
        actions={
          <button
            disabled={cancelling}
            onClick={() => {
              setCancelling(true);
              void api.cancel();
            }}
          >
            {cancelling ? 'Stopping…' : toPc ? 'Stop sending' : 'Stop the backup'}
          </button>
        }
      >
        <Running status={status} verb={toPc ? 'Sending' : 'Backing up'} />
      </Step>
    );
  }
  const done = <button className="primary" onClick={props.onExit}>Done</button>;
  if (status.state === 'done' && status.backup?.sent_to) {
    return (
      <Step
        title="Everything was sent"
        lead="The new PC has confirmed that it received the whole backup. Read the result there."
        actions={done}
      >
        <BackupResult done={status.backup} />
      </Step>
    );
  }
  if (status.state === 'done' && status.backup) {
    return (
      <Step
        title="The backup is complete"
        lead="Take the drive to the new PC, open Migrasoft there and choose Restore."
        actions={done}
      >
        <BackupResult done={status.backup} />
      </Step>
    );
  }
  const stopped = status.state === 'cancelled';
  return (
    <Step
      title={toPc
        ? stopped ? 'Sending was stopped' : 'Sending did not finish'
        : stopped ? 'The backup was stopped' : 'The backup did not finish'}
      lead={toPc
        ? 'Go back to try again with what you chose. If the new PC has stopped waiting, start it receiving again and use its new code. Files it had already restored stay there.'
        : stopped
          ? 'What had been written was removed from the drive. Go back to try again with what you chose.'
          : 'Go back to try again with what you chose.'}
      actions={<>
        <button onClick={props.onBack}>Back</button>
        {done}
      </>}
    >
      <Unfinished status={status} />
    </Step>
  );
}
