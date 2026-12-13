export type Summary = { id: string; timestamp: number; files: number; directories: number; bytes: number };
export type Report = { generation: Summary; new_chunks: number; reused_chunks: number };
export type IncrementalReport = { backup: Report; journal_available: boolean; files_reused_without_read: number };
export type Application = { name: string; version: string; publisher: string; scope: string; view: string; registry_id: string };
export type Inventory = { applications: Application[]; warnings: string[] };
export type System = { edition: string; build: string; display_version: string; architecture: string; profiles: { sid: string; path: string }[]; warnings: string[] };
export type Audit = { generations: number; retired_generations: number; orphan_bytes: number; referenced_objects: number; orphan_objects: number; pending_files: number; unexpected_entries: number };

export type Auth = { path: string; secret: string; recovery: boolean };
export type Execute = (label: string, action: () => Promise<void>) => Promise<void>;

/** Everything a view needs from the application: repository session, selection and the operation runner. */
export type Ctx = {
  auth: Auth;
  busy: boolean;
  ready: boolean;
  execute: Execute;
  setStatus: (status: string) => void;
  setPendingPeer: (pending: boolean) => void;
  format: (s: Summary) => string;

  path: string; updatePath: (value: string) => void;
  secret: string; setSecret: (value: string) => void;
  recovery: boolean; setRecovery: (value: boolean) => void;
  createRecovery: boolean; setCreateRecovery: (value: boolean) => void;
  token: string; setToken: (value: string) => void;
  source: string; setSource: (value: string) => void;
  baseline: string; setBaseline: (value: string) => void;
  destination: string; setDestination: (value: string) => void;
  archive: string; setArchive: (value: string) => void;
  generations: Summary[]; setGenerations: (value: Summary[]) => void;
  side: 'backup' | 'restore';
  id: string; setId: (value: string) => void;
  confirmed: boolean; setConfirmed: (value: boolean) => void;
  system: System | null; setSystem: (value: System | null) => void;
  inventory: Inventory | null; setInventory: (value: Inventory | null) => void;
};
