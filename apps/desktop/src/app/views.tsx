import React from 'react';
import { BackupPreflight, GenerationComparison } from '../BackupReview';
import { DockerImageExport, DockerImageLoad, GitMigration, InteractiveMsi, MsiBatch, ProfileIdentity, SqliteExport, SqliteRestore } from '../CompletionWorkflows';
import { DeveloperExports } from '../DeveloperExports';
import { HyperVMigration } from '../HyperVMigration';
import { InstallerWorkflow } from '../InstallerWorkflow';
import { NativeWsl, SignatureReview } from '../NativeMigration';
import { ApplicationMigration } from '../ApplicationMigration';
import { Peer } from '../Peer';
import { Permissions } from '../Permissions';
import { PersonalBackup, PersonalMerge } from '../PersonalBackup';
import { AclFileRestore, AclTreeRestore } from '../AclFileRestore';
import { ArchiveExplorer, RecoveryWorkflow } from '../RecoveryWorkflow';
import { Retention } from '../Retention';
import { BrokerLab, FolderSnapshot, JournalStatus, MetadataProbe, Preferences, PrivilegeProbe, SnapshotPreflight } from '../WindowsPreview';
import type { IconName } from './icons';
import { BackupFolder, GenerationBar, PortableArchive, RepositoryAudit, RepositoryConnect, RepositoryCreate, RestoreFolder, SelectiveRecovery, SystemInventory } from './panels';
import { Home } from './Home';
import type { Ctx } from './types';
import { ViewTabs } from './ui';

export type ViewId =
  | 'home' | 'repository' | 'backup' | 'restore'
  | 'settings' | 'applications' | 'developer'
  | 'peer'
  | 'retention' | 'audit' | 'inventory' | 'permissions'
  | 'hyperv' | 'wsl' | 'msi' | 'acl' | 'merge' | 'lab';

export type Group = 'start' | 'files' | 'move' | 'transfer' | 'maintain' | 'advanced';

export type ViewDef = {
  id: ViewId;
  group: Group;
  label: string;
  icon: IconName;
  title: string;
  summary: string;
  badge?: 'Experimental' | 'Lab';
  /** The view works either from this PC (back up) or onto it (restore); the header shows the switch and `ctx.side` holds the choice. */
  directional?: boolean;
  render: (c: Ctx, go: (id: ViewId) => void) => React.ReactNode;
};

export const groupLabels: Record<Group, string> = {
  start: '',
  files: 'Files',
  move: 'Move this PC',
  transfer: 'Transfer',
  maintain: 'Maintain',
  advanced: 'Advanced',
};

const props = (c: Ctx) => ({ busy: c.busy, execute: c.execute, setStatus: c.setStatus });
const keyed = (name: string, ...parts: unknown[]) => JSON.stringify([name, ...parts]);

export const views: ViewDef[] = [
  {
    id: 'home', group: 'start', label: 'Home', icon: 'home', title: 'Moving to a new PC', summary: 'Work through the steps in order, or open any task from the sidebar.',
    render: (c, go) => <Home c={c} go={go} />,
  },
  {
    id: 'repository', group: 'files', label: 'Repository', icon: 'repository', title: 'Repository', summary: 'Open an encrypted repository, or create one on local or external storage.',
    render: c => <div className="two-up">{RepositoryConnect(c)}{RepositoryCreate(c)}</div>,
  },
  {
    id: 'backup', group: 'files', label: 'Back up', icon: 'backup', title: 'Back up', summary: 'Save folders to the open repository as a new verified generation.',
    render: c => (
      <ViewTabs label="Back up" items={[
        { id: 'folder', label: 'Folder', content: <div className="two-up">{BackupFolder(c)}<BackupPreflight key={keyed('BackupPreflight', c.source)} source={c.source} {...props(c)} /></div> },
        { id: 'personal', label: 'Windows folders', content: <PersonalBackup key={keyed('PersonalBackup', c.path, c.recovery)} auth={c.auth} {...props(c)} /> },
        { id: 'snapshot', label: 'Snapshot (VSS)', content: <FolderSnapshot key={keyed('FolderSnapshot', c.path, c.source, c.recovery)} source={c.source} auth={c.auth} {...props(c)} /> },
      ]} />
    ),
  },
  {
    id: 'restore', group: 'files', label: 'Restore', icon: 'restore', title: 'Restore', summary: 'Pick a generation, then restore it whole, recover selected files, or move it as an archive.',
    render: c => (
      <>
        {GenerationBar(c)}
        <ViewTabs label="Restore" items={[
          { id: 'folder', label: 'Restore folder', content: RestoreFolder(c) },
          { id: 'selective', label: 'Selective recovery', content: SelectiveRecovery(c) },
          { id: 'steps', label: 'Step by step', content: <RecoveryWorkflow key={keyed('RecoveryWorkflow', c.path, c.recovery)} auth={c.auth} generations={c.generations} {...props(c)} /> },
          { id: 'archive', label: 'Portable archive', content: PortableArchive(c) },
        ]} />
      </>
    ),
  },
  {
    id: 'settings', directional: true, group: 'move', label: 'Settings', icon: 'settings', title: 'Windows settings', summary: 'Capture your preferences, and review what can be restored on the new PC before anything changes.',
    render: c => {
      const { side } = c;
      return (
        <>
          {side === 'restore' && GenerationBar(c)}
          <Preferences key={keyed('Preferences', side, c.path, c.id, c.recovery)} mode={side} auth={c.auth} id={c.id} {...props(c)} />
          </>
      );
    },
  },
  {
    id: 'applications', directional: true, group: 'move', label: 'Applications', icon: 'apps', title: 'Applications', summary: 'Inventory installed software, and rebuild installers from trusted offline copies.',
    render: c => {
      const { side } = c;
      return (
        <>
          {side === 'restore' && GenerationBar(c)}
          <ViewTabs label="Applications" items={[
            { id: 'inventory', label: 'Application list', content: <ApplicationMigration key={keyed('ApplicationMigration', side, c.path, c.id, c.recovery)} mode={side} auth={c.auth} id={c.id} {...props(c)} /> },
            { id: 'installers', label: 'Offline installers', content: <InstallerWorkflow key={keyed('InstallerWorkflow', side, c.path, c.id, c.recovery)} mode={side} auth={c.auth} id={c.id} {...props(c)} /> },
            { id: 'trust', label: 'Installer trust', content: <SignatureReview key={keyed('SignatureReview', side)} {...props(c)} /> },
          ]} />
          </>
      );
    },
  },
  {
    id: 'developer', directional: true, group: 'move', label: 'Developer tools', icon: 'code', title: 'Developer tools', summary: 'Carry Git repositories, SQLite databases, Docker images and exported bundles across.',
    render: c => {
      const { side } = c;
      return (
        <>
          {side === 'restore' && GenerationBar(c)}
          <ViewTabs label="Developer tools" items={[
            { id: 'git', label: 'Git', content: <GitMigration key={`git-${side}`} mode={side} {...props(c)} /> },
            { id: 'sqlite', label: 'SQLite', content: side === 'backup' ? <SqliteExport {...props(c)} /> : <SqliteRestore {...props(c)} /> },
            { id: 'docker', label: 'Docker', content: side === 'backup' ? <DockerImageExport {...props(c)} /> : <DockerImageLoad {...props(c)} /> },
            { id: 'bundles', label: 'Export bundles', content: <DeveloperExports key={keyed('DeveloperExports', side, c.path, c.id, c.recovery)} mode={side} auth={c.auth} id={c.id} {...props(c)} /> },
          ]} />
          </>
      );
    },
  },
  {
    id: 'peer', group: 'transfer', label: 'Peer transfer', icon: 'transfer', title: 'Peer transfer', summary: 'Send an encrypted archive straight to another PC on your local network.',
    render: c => <Peer {...props(c)} setPending={c.setPendingPeer} />,
  },
  {
    id: 'retention', group: 'maintain', label: 'Retention', icon: 'retention', title: 'Retention', summary: 'Retire, reactivate and clean up old generations. Every step is reversible until a purge.',
    render: c => (
      <Retention key={keyed('Retention', c.path, c.recovery)} auth={c.auth} {...props(c)} onChanged={() => { c.setGenerations([]); c.setId(''); c.setConfirmed(false); }} />
    ),
  },
  {
    id: 'audit', group: 'maintain', label: 'Audit and compare', icon: 'verify', title: 'Audit and compare', summary: 'Check a repository end to end, compare two generations, or browse what a backup holds.',
    render: c => (
      <ViewTabs label="Audit and compare" items={[
        { id: 'audit', label: 'Repository audit', content: RepositoryAudit(c) },
        { id: 'compare', label: 'Compare generations', content: <>{GenerationBar(c)}<GenerationComparison key={keyed('GenerationComparison', c.path, c.recovery, c.generations.map(g => g.id))} auth={c.auth} ids={c.generations.map(g => g.id)} {...props(c)} /></> },
        { id: 'explore', label: 'Browse a backup', content: <>{GenerationBar(c)}<ArchiveExplorer key={keyed('ArchiveExplorer', c.path, c.id, c.recovery)} auth={c.auth} id={c.id} {...props(c)} /></> },
      ]} />
    ),
  },
  {
    id: 'inventory', group: 'maintain', label: 'This PC', icon: 'inventory', title: 'This PC', summary: 'Read-only checks of Windows, profiles, files, privileges and the NTFS change journal.',
    render: c => (
      <ViewTabs label="This PC" items={[
        { id: 'system', label: 'Windows and apps', content: SystemInventory(c) },
        { id: 'entry', label: 'File or folder', content: <MetadataProbe {...props(c)} /> },
        { id: 'identity', label: 'Profile identity', content: <ProfileIdentity {...props(c)} /> },
        { id: 'privileges', label: 'Privileges', content: <PrivilegeProbe {...props(c)} /> },
        { id: 'journal', label: 'Change journal', content: <JournalStatus {...props(c)} /> },
        { id: 'volumes', label: 'Snapshot volumes', content: <SnapshotPreflight {...props(c)} /> },
      ]} />
    ),
  },
  {
    id: 'permissions', directional: true, group: 'maintain', label: 'Permissions', icon: 'permissions', title: 'File permissions', summary: 'Preview owner, group and access-control data for an entry. Nothing is applied.',
    render: c => {
      const { side } = c;
      return (
        <>
          {side === 'restore' && GenerationBar(c)}
          <Permissions key={keyed('Permissions', side, c.path, c.id, c.recovery)} mode={side} auth={c.auth} id={c.id} {...props(c)} />
          </>
      );
    },
  },
  {
    id: 'hyperv', directional: true, group: 'advanced', label: 'Hyper-V', icon: 'advanced', badge: 'Experimental', title: 'Hyper-V virtual machines', summary: 'Export a powered-off virtual machine, or import a copy of one.',
    render: c => { const { side } = c; return <HyperVMigration key={keyed('HyperVMigration', side)} mode={side} {...props(c)} />; },
  },
  {
    id: 'wsl', directional: true, group: 'advanced', label: 'WSL', icon: 'advanced', badge: 'Experimental', title: 'WSL distributions', summary: 'Export a quiescent distribution, or import one as a new WSL 2 distribution.',
    render: c => { const { side } = c; return <NativeWsl key={keyed('NativeWsl', side)} mode={side} {...props(c)} />; },
  },
  {
    id: 'msi', group: 'advanced', label: 'MSI installation', icon: 'advanced', badge: 'Experimental', title: 'MSI installation', summary: 'Install reviewed MSI packages on this PC, singly or in dependency order.',
    render: c => (
      <ViewTabs label="MSI installation" items={[
        { id: 'one', label: 'One package', content: <InteractiveMsi {...props(c)} /> },
        { id: 'batch', label: 'Batch', content: <MsiBatch {...props(c)} /> },
      ]} />
    ),
  },
  {
    id: 'acl', group: 'advanced', label: 'Protected recovery', icon: 'advanced', badge: 'Experimental', title: 'Protected recovery', summary: 'Restore files or trees with their owner and access-control data, under restrictions.',
    render: c => (
      <>
        {GenerationBar(c)}
        <ViewTabs label="Protected recovery" items={[
          { id: 'file', label: 'One file', content: <AclFileRestore key={keyed('AclFileRestore', c.path, c.id, c.recovery)} auth={c.auth} id={c.id} {...props(c)} /> },
          { id: 'tree', label: 'A tree', content: <AclTreeRestore key={keyed('AclTreeRestore', c.path, c.id, c.recovery)} auth={c.auth} id={c.id} {...props(c)} /> },
        ]} />
      </>
    ),
  },
  {
    id: 'merge', group: 'advanced', label: 'Profile merge', icon: 'advanced', badge: 'Experimental', title: 'Merge into my profile', summary: 'Restore approved files into your current user profile, never overwriting changed ones.',
    render: c => <>{GenerationBar(c)}<PersonalMerge key={keyed('PersonalMerge', c.path, c.id, c.recovery)} auth={c.auth} id={c.id} {...props(c)} /></>,
  },
  {
    id: 'lab', group: 'advanced', label: 'Elevated worker', icon: 'advanced', badge: 'Lab', title: 'Elevated worker', summary: 'A laboratory diagnostic for a temporary administrator helper. Not part of the supported product.',
    render: c => <BrokerLab {...props(c)} />,
  },
];

export const viewById = (id: ViewId) => views.find(v => v.id === id)!;
