import type { Page } from '@playwright/test';

/** How the mocked PC differs from the default for one test. */
export interface Scenario {
  elevated?: boolean;
  /** The signed-in user is not an administrator, so restarting would run the app as someone else. */
  standardUser?: boolean;
  /** What the Windows consent prompt answers. */
  elevationGranted?: boolean;
  noDrives?: boolean;
  noBackups?: boolean;
  /** The backup or restore ends this way. */
  outcome?: 'done' | 'failed' | 'cancelled';
  /** The password that opens the protected backup. */
  password?: string;
  /** No PC is found waiting to receive. */
  noPcs?: boolean;
  /** This PC cannot listen for another one. */
  cannotReceive?: boolean;
  /** The backup to restore holds two people's profiles, Ann's and Ben's. */
  twoProfiles?: boolean;
  /** The list of installed applications cannot be read. */
  noApplications?: boolean;
  /** The Windows settings cannot be read. */
  noSettings?: boolean;
  /** A job was already running when the window opened, as after a reload. */
  alreadyRunning?: boolean;
  /** Applying the settings on restore wrote nothing, for this reason. */
  settingsNotApplied?: string;
  /** The folder chosen in the Windows folder picker, or null if the user cancels it. */
  picked?: string | null;
  /** The backup's Windows settings were saved by a version this one does not read. */
  settingsFromAnotherVersion?: boolean;
  /** Applying the settings stopped part-way and could not all be put back. */
  settingsStopped?: boolean;
  /** No registry value needed writing: every one was already on this PC and was kept. */
  registryAllKept?: boolean;
  /** An application's registry key could not be read when the backup was made. */
  registryLeftOut?: boolean;
  /** Drive C: has less room than the backup holds. */
  littleRoom?: boolean;
  /** The backup's or restore's report cannot be written to the desktop. */
  reportNotSaved?: boolean;
  /** The app could not start its log. */
  noLog?: boolean;
  /** The applications' registry settings belong to a profile that was not put into the signed-in user's. */
  settingsNotMine?: boolean;
  /** The desktop picture from the backup could not be set. */
  pictureNotSet?: boolean;
}

/**
 * Replaces the native commands with a sample PC before the page loads, then
 * opens the app. Every call is recorded on `window.__calls` for the test to read.
 */
export async function openWithMockIpc(page: Page, scenario: Scenario = {}) {
  await page.addInitScript((scenario: Scenario) => {
    const calls: { cmd: string; args: unknown }[] = [];
    Object.defineProperty(window, '__calls', { value: calls });
    const firefox = ['AppData', 'Roaming', 'Mozilla', 'Firefox'];
    const applications = [
      { name: 'Mozilla Firefox', version: '133.0', publisher: 'Mozilla', data: [firefox], registry: [] },
      { name: 'Slack', version: '4.41', publisher: 'Slack Technologies', data: [['AppData', 'Roaming', 'Slack']], registry: [] },
      { name: 'Contoso Accounting', version: '9.2', publisher: 'Contoso', data: [], registry: [] },
      { name: 'PuTTY release 0.81', version: '0.81', publisher: 'Simon Tatham', data: [], registry: [['SimonTatham', 'PuTTY']] },
    ];
    const totals = {
      files: 48213, directories: 3120, bytes: 61_500_000_000, skipped: 2,
      skipped_listed: [
        { root: 0, path: 'Documents\\budget.xlsx', reason: 'The process cannot access the file because it is being used by another process.' },
        { root: 0, path: 'OneDrive\\Photos\\2019.zip', reason: 'an online-only file (not downloaded)' },
      ],
    };
    // A sample job counts for 0.6 seconds, runs for 1.2 more, then ends.
    let started = scenario.alreadyRunning ? Date.now() + 3_600_000 : 0;
    let restoring = false;
    let cancelled = false;
    // Sending: the code the new PC shows, and what the old PC's user typed.
    const shownCode = '48217736';
    let sentTo = '';
    let typedCode = '';
    // Receiving: when this PC began waiting, and when the user chose what to put back.
    let waitingSince = 0;
    let chose = 0;
    // The names of what the last backup carried, in the order it was asked for.
    let roots: string[] = [];
    // A backup to a drive is read back for 0.9 seconds after it is written, unless that is skipped.
    let skippedCheck = false;
    const checkingNow = () => {
      const elapsed = Date.now() - started;
      return started > 0 && !restoring && !sentTo && !skippedCheck && elapsed >= 1800 && elapsed < 2700;
    };
    const named = (request: { profiles: string[]; folders: string[] }) =>
      [...request.profiles, ...request.folders].map(path => path.split('\\').filter(Boolean).at(-1) ?? path);
    const info = {
      computer: 'OLD-PC',
      created: 1_797_206_400,
      bytes: 61_500_000_000,
      roots: [
        { kind: 'profile', label: 'Ann', origin: 'C:\\Users\\Ann' },
        ...(scenario.twoProfiles ? [{ kind: 'profile', label: 'Ben', origin: 'C:\\Users\\Ben' }] : []),
        { kind: 'folder', label: 'Projects', origin: 'D:\\Projects' },
      ],
      applications,
      settings: scenario.settingsFromAnotherVersion ? null : 27,
      settings_error: scenario.settingsFromAnotherVersion ? 'they were saved by another version of Migrasoft' : null,
    };
    const invoke = async (cmd: string, args?: Record<string, any>) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'wizard_overview':
          return {
            computer: 'OLD-PC',
            elevated: scenario.elevated ?? false,
            can_elevate: !scenario.elevated && !scenario.standardUser,
            profiles: [
              { sid: 'S-1-5-21-1-2-3-1001', name: 'Ann', path: 'C:\\Users\\Ann', current: true },
              { sid: 'S-1-5-21-1-2-3-1002', name: 'Ben', path: 'C:\\Users\\Ben', current: false },
            ],
          };
        case 'wizard_restart_as_administrator':
          return scenario.elevationGranted ?? false;
        case 'wizard_applications':
          if (scenario.noApplications) throw 'The list of installed applications could not be read.';
          return { applications, other: [['AppData', 'Roaming', 'NuGet'], ['AppData', 'Local', 'Blender Foundation']] };
        case 'wizard_settings':
          if (scenario.noSettings) throw 'Windows did not answer.';
          return [
            { label: 'Light app theme', applied: true },
            { label: 'Mouse pointer speed', applied: true },
            { label: 'Start layout', applied: false },
          ];
        case 'wizard_drives':
          return scenario.noDrives ? [] : [
            { root: 'C:\\', label: 'Windows', removable: false, free: scenario.littleRoom ? 20_000_000_000 : 120_000_000_000, total: 500_000_000_000 },
            { root: 'E:\\', label: 'SANDISK', removable: true, free: 230_000_000_000, total: 256_000_000_000 },
          ];
        case 'wizard_find_backups':
          return scenario.noBackups ? [] : [
            { folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-14', name: 'Migrasoft Backup OLD-PC 2026-12-14', protected: true },
            { folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-01', name: 'Migrasoft Backup OLD-PC 2026-12-01', protected: false },
          ];
        case 'wizard_open_backup':
          if (args?.folder.endsWith('2026-12-14') && args.password !== (scenario.password ?? 'correct horse')) {
            throw args.password ? 'The password is not correct for this backup.' : 'This backup needs its password.';
          }
          return info;
        case 'wizard_find_pcs':
          return scenario.noPcs ? [] : [{ name: 'NEW-PC', address: '192.168.1.20:47474' }];
        case 'wizard_start_send':
          if (!/^[\d.]+(:\d+)?$/.test(args?.address.trim())) {
            throw "Enter the new PC's address as it is shown there, such as 192.168.1.20.";
          }
          started = Date.now(); restoring = false; cancelled = false; waitingSince = 0;
          sentTo = args?.address.split(':')[0]; typedCode = args?.code.replace(/[\s-]/g, '');
          roots = named(args?.request);
          return null;
        case 'wizard_start_receive':
          if (scenario.cannotReceive) throw 'This PC could not start listening for the old PC: the address is in use.';
          waitingSince = Date.now(); chose = 0; restoring = true; cancelled = false;
          return null;
        case 'wizard_continue_receive':
          chose = Date.now(); started = chose;
          return null;
        case 'wizard_start_backup':
          if (args?.request.destination === 'C:\\' && scenario.outcome === 'failed') {
            throw 'The backup cannot be written inside C:\\, which is being backed up. Choose another drive.';
          }
          started = Date.now(); restoring = false; cancelled = false; waitingSince = 0; sentTo = '';
          skippedCheck = false;
          roots = named(args?.request);
          return null;
        case 'wizard_start_restore':
          started = Date.now(); restoring = true; cancelled = false; waitingSince = 0;
          return null;
        case 'wizard_choose_folder':
          return scenario.picked === undefined ? 'D:\\Photos' : scenario.picked;
        case 'wizard_save_report':
          if (scenario.reportNotSaved) throw 'Access is denied.';
          return `C:\\Users\\Ann\\Desktop\\Migrasoft ${restoring ? 'restore' : 'backup'} report.txt`;
        case 'wizard_cancel':
          // While a backup is being checked, stopping skips the check and keeps the backup.
          if (checkingNow()) skippedCheck = true;
          // A backup that has already finished has nothing left to stop.
          else if (!(started > 0 && !restoring && !sentTo && Date.now() - started >= 1800)) cancelled = true;
          return null;
        case 'wizard_status': {
          const receiving = waitingSince
            ? { code: shownCode, addresses: ['192.168.1.20', '169.254.7.7'], connected: false }
            : null;
          const base = {
            restoring, files: 0, bytes: 0, current: '', measuring: false, checking: false, total_bytes: 0,
            receiving, incoming: null, choosing: false, message: '', backup: null, restore: null,
            log: scenario.noLog ? '' : 'C:\\Users\\Ann\\AppData\\Local\\org.migrasoft.app\\logs\\Migrasoft.log',
          };
          // Nothing has been started: the app asks once when its window opens.
          if (!started && !waitingSince) return { ...base, state: 'idle' };
          if (cancelled || scenario.outcome === 'cancelled') return { ...base, state: 'cancelled' };
          if (sentTo && typedCode !== shownCode) {
            return { ...base, state: 'failed', message: 'The code is not the one shown on the new PC.' };
          }
          // The old PC connects 0.7 seconds after this one starts waiting.
          if (waitingSince && !chose) {
            const arrived = Date.now() - waitingSince > 700;
            return { ...base, state: 'running', incoming: arrived ? info : null, choosing: arrived, total_bytes: arrived ? 61_500_000_000 : 0 };
          }
          if (waitingSince) base.incoming = info as any;
          // Started before the window opened, and nowhere near done.
          if (started > Date.now()) return { ...base, state: 'running' };
          // A backup counts first; then both show how far they are through the total.
          const elapsed = Date.now() - started;
          const counting = restoring ? 0 : 600;
          if (elapsed < counting) return { ...base, state: 'running', measuring: true };
          if (elapsed < counting + 1200) {
            const part = (elapsed - counting) / 1200;
            return { ...base, state: 'running', files: Math.round(part * 48213), bytes: Math.round(part * 61_500_000_000), total_bytes: 61_500_000_000, current: 'Documents\\Taxes\\2025.pdf' };
          }
          if (scenario.outcome === 'failed') {
            return { ...base, state: 'failed', message: 'There is not enough space on the disk.' };
          }
          if (checkingNow()) {
            const part = (elapsed - 1800) / 900;
            return { ...base, state: 'running', checking: true, files: Math.round(part * 48213), bytes: Math.round(part * 61_500_000_000), total_bytes: 61_500_000_000, current: 'Documents\\Taxes\\2025.pdf' };
          }
          if (restoring) {
            return {
              ...base, state: 'done',
              restore: {
                report: { files: 48100, directories: 3120, bytes: 61_400_000_000, kept: 111, skipped: 1,
                  skipped_listed: [{ root: 0, path: 'Desktop\\notes.txt', reason: 'Access is denied.' }], backup: totals },
                settings: scenario.settingsNotApplied
                  ? { status: 'no_changes', changed: [], same: 0, by_hand: [], detail: scenario.settingsNotApplied }
                  : scenario.settingsStopped
                  ? {
                    status: 'recovery_required',
                    changed: [
                      { id: 'theme.apps_light', label: 'Light app theme', before: 1, after: 0 },
                      { id: 'region.short_date', label: 'Short date format', before: 'M/d/yyyy', after: 'dd/MM/yyyy' },
                    ],
                    same: 20, by_hand: [], detail: 'another program changed a setting while it was being applied',
                  }
                  : {
                    status: 'applied',
                    changed: [{ id: 'theme.apps_light', label: 'Light app theme', before: 1, after: 0 }],
                    same: 20,
                    by_hand: [{ label: 'Start layout', value: 2 }],
                    detail: '',
                  },
                settings_error: null,
                reinstall: [applications[1], applications[2]],
                applications_listed: true,
                application_settings: scenario.settingsNotMine ? null
                  : scenario.registryAllKept ? { applications: 1, written: 0, kept: 45, failed: 2 }
                  : { applications: 1, written: 42, kept: 3, failed: 0 },
                application_settings_note: scenario.settingsNotMine
                  ? 'They belong with a profile from the old PC that was not put into yours.' : null,
                desktop_picture: !scenario.pictureNotSet,
                desktop_picture_error: scenario.pictureNotSet ? 'The file is not a picture.' : null,
              },
            };
          }
          // With administrator rights files are read from a snapshot, so none are skipped for being open.
          const snapshot = scenario.elevated
            ? { snapshot: true, snapshot_note: '' }
            : { snapshot: false, snapshot_note: 'Migrasoft was not started as administrator.' };
          const carried = scenario.elevated ? { ...totals, skipped: 1, skipped_listed: [totals.skipped_listed[1]] } : totals;
          if (sentTo) return { ...base, state: 'done', backup: { folder: '', sent_to: sentTo, protected: true, checked: false, ...snapshot, roots, settings_left_out: [], totals: carried } };
          return { ...base, state: 'done', backup: { folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-14', sent_to: null, protected: true, checked: !skippedCheck, ...snapshot, roots, settings_left_out: scenario.registryLeftOut ? ['SimonTatham\\PuTTY'] : [], totals: carried } };
        }
        default:
          throw `Unexpected command ${cmd}`;
      }
    };
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: { invoke } });
  }, scenario);
  await page.goto('/');
}

/** The arguments of the last call to a native command. */
export async function lastCall(page: Page, cmd: string): Promise<any> {
  return page.evaluate(
    name => (window as any).__calls.filter((c: { cmd: string }) => c.cmd === name).at(-1)?.args,
    cmd,
  );
}
