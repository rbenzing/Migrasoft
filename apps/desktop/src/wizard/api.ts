// The native commands the wizard calls, and the shapes they return.
import { invoke } from '@tauri-apps/api/core';

export interface Profile {
  sid: string;
  name: string;
  path: string;
  /** The account running the app. Other profiles need administrator rights. */
  current: boolean;
}

export interface Overview {
  computer: string;
  elevated: boolean;
  /** True if the app can restart as administrator and still be this user's. */
  can_elevate: boolean;
  profiles: Profile[];
}

export interface Application {
  name: string;
  version: string;
  publisher: string;
  /** Data folders below a profile, each as a list of names starting with AppData. */
  data: string[][];
  /** The application's keys in the signed-in user's registry, as names below Software. */
  registry: string[][];
}

export interface ApplicationList {
  applications: Application[];
  /** Data folders that no listed application claims. */
  other: string[][];
}

export interface SettingRow {
  label: string;
  /** True if the app sets it on the new PC; false if the user sets it by hand. */
  applied: boolean;
}

export interface Drive {
  root: string;
  label: string;
  removable: boolean;
  free: number;
  total: number;
}

export interface Skipped {
  root: number;
  path: string;
  reason: string;
}

export interface Totals {
  files: number;
  directories: number;
  bytes: number;
  skipped: number;
  skipped_listed: Skipped[];
}

export interface BackupDone {
  /** The backup's folder on a drive, or empty when it was sent to another PC. */
  folder: string;
  /** The PC the backup was sent to, when it was sent. */
  sent_to: string | null;
  /** True if files were read from a Windows snapshot, so files in use are included. */
  snapshot: boolean;
  /** Why no snapshot was used, when none was. */
  snapshot_note: string;
  protected: boolean;
  /** True if the backup was read back from the drive and found whole; false if that was skipped. */
  checked: boolean;
  /** The names of the top-level folders, in the order the skipped items number them. */
  roots: string[];
  /** Applications' registry keys that were to be carried and could not be read. */
  settings_left_out: string[];
  totals: Totals;
}

export interface SettingChange {
  id: string;
  label: string;
  before: number | string;
  after: number | string;
}

export interface CarriedSettings {
  status: 'applied' | 'no_changes' | 'rolled_back' | 'recovery_required';
  changed: SettingChange[];
  same: number;
  by_hand: { label: string; value: number | string }[];
  detail: string;
}

export interface RestoreDone {
  /** True if the backup has a list of applications at all. */
  applications_listed: boolean;
  report: {
    files: number;
    directories: number;
    bytes: number;
    kept: number;
    skipped: number;
    skipped_listed: Skipped[];
    backup: Totals;
  };
  settings: CarriedSettings | null;
  settings_error: string | null;
  reinstall: Application[];
  /** What putting the applications' registry settings back did, if the backup had any that belonged here. */
  application_settings: { applications: number; written: number; kept: number; failed: number } | null;
  /** Why those settings were not put back, when they were not. */
  application_settings_note: string | null;
  /** True if the desktop picture from the backup is now this PC's. */
  desktop_picture: boolean;
  desktop_picture_error: string | null;
}

export interface Status {
  state: 'idle' | 'running' | 'done' | 'failed' | 'cancelled';
  restoring: boolean;
  files: number;
  bytes: number;
  current: string;
  /** True while a backup counts what it will carry, before it writes anything. */
  measuring: boolean;
  /** True while a finished backup is read back from the drive to check it. */
  checking: boolean;
  /** Bytes the job expects to handle, or 0 if that is not known. */
  total_bytes: number;
  /** Set while this PC waits to receive, and until the transfer ends. */
  receiving: { code: string; addresses: string[]; connected: boolean } | null;
  /** What the arriving backup holds, once the old PC has connected. */
  incoming: BackupInfo | null;
  /** True while the arriving backup waits for the user to choose what to put back. */
  choosing: boolean;
  message: string;
  backup: BackupDone | null;
  restore: RestoreDone | null;
  /** The app's log file, or empty if it has none. */
  log: string;
}

export interface FoundPc {
  name: string;
  address: string;
}

export interface ReceiveRequest {
  targets: (string | null)[];
  replace_existing: boolean;
  /** Put application data back even where a file is already there. */
  replace_application_data: boolean;
  settings: boolean;
}

export interface Found {
  folder: string;
  name: string;
  protected: boolean;
}

export interface BackupInfo {
  computer: string;
  created: number;
  /** How many bytes of files the backup was counted to hold when it was made. */
  bytes: number;
  roots: { kind: 'profile' | 'folder'; label: string; origin: string }[];
  applications: Application[];
  settings: number | null;
  /** Why the settings the backup holds cannot be applied, when it holds some that this app does not read. */
  settings_error: string | null;
}

export interface BackupRequest {
  profiles: string[];
  folders: string[];
  applications: Application[];
  other_data: string[][];
  settings: boolean;
  destination: string;
  password: string | null;
}

export interface RestoreRequest {
  folder: string;
  password: string | null;
  targets: (string | null)[];
  replace_existing: boolean;
  /** Put application data back even where a file is already there. */
  replace_application_data: boolean;
  settings: boolean;
}

export const api = {
  overview: () => invoke<Overview>('wizard_overview'),
  applications: (profiles: string[]) => invoke<ApplicationList>('wizard_applications', { profiles }),
  settings: () => invoke<SettingRow[]>('wizard_settings'),
  drives: () => invoke<Drive[]>('wizard_drives'),
  startBackup: (request: BackupRequest) => invoke<void>('wizard_start_backup', { request }),
  status: () => invoke<Status>('wizard_status'),
  cancel: () => invoke<void>('wizard_cancel'),
  findBackups: () => invoke<Found[]>('wizard_find_backups'),
  openBackup: (folder: string, password: string | null) =>
    invoke<BackupInfo>('wizard_open_backup', { folder, password }),
  startRestore: (request: RestoreRequest) => invoke<void>('wizard_start_restore', { request }),
  restartAsAdministrator: () => invoke<boolean>('wizard_restart_as_administrator'),
  findPcs: () => invoke<FoundPc[]>('wizard_find_pcs'),
  startSend: (request: BackupRequest, address: string, code: string) =>
    invoke<void>('wizard_start_send', { request, address, code }),
  startReceive: () => invoke<void>('wizard_start_receive'),
  continueReceive: (request: ReceiveRequest) => invoke<void>('wizard_continue_receive', { request }),
  /** Opens the Windows folder picker. Nothing if the user cancels. */
  chooseFolder: () => invoke<string | null>('wizard_choose_folder'),
  /** Saves the finished backup's or restore's report on the desktop, once, and returns the file. */
  saveReport: (report: string) => invoke<string>('wizard_save_report', { report }),
};

/** A native command's failure as text for the user. */
export function message(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : String(error);
}

const UNITS = ['bytes', 'KB', 'MB', 'GB', 'TB'];

/** A size for people: "1.5 GB", "320 MB". */
export function size(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toFixed(digits)} ${UNITS[unit]}`;
}

export function count(n: number, one: string, many: string): string {
  return `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
}

/** A day for people: "December 14, 2026". */
export const longDate = (when: Date | number) => new Date(when).toLocaleDateString('en-US', { dateStyle: 'long' });

/** The skipped items as lines of a saved report, under `heading`. Nothing if none were skipped. */
export function skippedLines(heading: string, total: number, listed: Skipped[], roots: string[]): string[] {
  if (total === 0) return [];
  const lines = ['', heading];
  for (const item of listed) {
    const root = roots[item.root];
    lines.push(`- ${root ? `${root}\\` : ''}${item.path}: ${item.reason}`);
  }
  if (total > listed.length) lines.push(`The first ${listed.length.toLocaleString('en-US')} are listed.`);
  return lines;
}

/** A data folder as the user would see it in File Explorer. */
export function folderPath(names: string[]): string {
  return names.join('\\');
}
