import type { Page } from '@playwright/test';

/** How the mocked PC differs from the default for one test. */
export interface Scenario {
  elevated?: boolean;
  /** What the Windows consent prompt answers. */
  elevationGranted?: boolean;
  noDrives?: boolean;
  noBackups?: boolean;
  /** The backup or restore ends this way. */
  outcome?: 'done' | 'failed' | 'cancelled';
  /** The password that opens the protected backup. */
  password?: string;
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
      { name: 'Mozilla Firefox', version: '133.0', publisher: 'Mozilla', data: [firefox] },
      { name: 'Slack', version: '4.41', publisher: 'Slack Technologies', data: [['AppData', 'Roaming', 'Slack']] },
      { name: 'Contoso Accounting', version: '9.2', publisher: 'Contoso', data: [] },
    ];
    const totals = {
      files: 48213, directories: 3120, bytes: 61_500_000_000, skipped: 2,
      skipped_listed: [
        { root: 0, path: 'Documents\\budget.xlsx', reason: 'The process cannot access the file because it is being used by another process.' },
        { root: 0, path: 'OneDrive\\Photos\\2019.zip', reason: 'an online-only file (not downloaded)' },
      ],
    };
    // A sample job counts for 0.6 seconds, runs for 1.2 more, then ends.
    let started = 0;
    let restoring = false;
    let cancelled = false;
    const invoke = async (cmd: string, args?: Record<string, any>) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'wizard_overview':
          return {
            computer: 'OLD-PC',
            elevated: scenario.elevated ?? false,
            profiles: [
              { sid: 'S-1-5-21-1-2-3-1001', name: 'Ann', path: 'C:\\Users\\Ann', current: true },
              { sid: 'S-1-5-21-1-2-3-1002', name: 'Ben', path: 'C:\\Users\\Ben', current: false },
            ],
          };
        case 'wizard_restart_as_administrator':
          return scenario.elevationGranted ?? false;
        case 'wizard_applications':
          return { applications, other: [['AppData', 'Roaming', 'NuGet'], ['AppData', 'Local', 'Blender Foundation']] };
        case 'wizard_settings':
          return [
            { label: 'Light app theme', applied: true },
            { label: 'Mouse pointer speed', applied: true },
            { label: 'Start layout', applied: false },
          ];
        case 'wizard_drives':
          return scenario.noDrives ? [] : [
            { root: 'C:\\', label: 'Windows', removable: false, free: 120_000_000_000, total: 500_000_000_000 },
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
          return {
            computer: 'OLD-PC',
            created: 1_797_206_400,
            roots: [
              { kind: 'profile', label: 'Ann', origin: 'C:\\Users\\Ann' },
              { kind: 'folder', label: 'Projects', origin: 'D:\\Projects' },
            ],
            applications,
            settings: 27,
          };
        case 'wizard_start_backup':
          if (args?.request.destination === 'C:\\' && scenario.outcome === 'failed') {
            throw 'The destination is inside a folder that is being backed up.';
          }
          started = Date.now(); restoring = false; cancelled = false;
          return null;
        case 'wizard_start_restore':
          started = Date.now(); restoring = true; cancelled = false;
          return null;
        case 'wizard_cancel':
          cancelled = true;
          return null;
        case 'wizard_status': {
          const base = { restoring, files: 0, bytes: 0, current: '', measuring: false, total_bytes: 0, message: '', backup: null, restore: null };
          if (cancelled || scenario.outcome === 'cancelled') return { ...base, state: 'cancelled' };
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
          if (restoring) {
            return {
              ...base, state: 'done',
              restore: {
                report: { files: 48100, directories: 3120, bytes: 61_400_000_000, kept: 111, skipped: 1,
                  skipped_listed: [{ root: 0, path: 'Desktop\\notes.txt', reason: 'Access is denied.' }], backup: totals },
                settings: {
                  status: 'applied',
                  changed: [{ id: 'theme.apps_light', label: 'Light app theme', before: 1, after: 0 }],
                  same: 20,
                  by_hand: [{ label: 'Start layout', value: 2 }],
                  detail: '',
                },
                settings_error: null,
                reinstall: [applications[1], applications[2]],
              },
            };
          }
          return { ...base, state: 'done', backup: { folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-14', protected: true, totals } };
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
