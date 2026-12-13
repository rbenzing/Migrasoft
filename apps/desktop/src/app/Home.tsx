import React from 'react';
import { Icon } from './icons';
import type { Ctx } from './types';
import type { ViewId } from './views';

const steps: { view: ViewId; title: string; text: string; action: string }[] = [
  { view: 'repository', title: 'Open or create a repository', text: 'An encrypted folder on local or external storage holds everything you back up.', action: 'Open' },
  { view: 'backup', title: 'Back up your files', text: 'Each backup is a new verified generation; unchanged data is reused.', action: 'Back up' },
  { view: 'settings', title: 'Capture settings, applications and developer tools', text: 'Review what can be restored on the new PC before anything changes.', action: 'Review' },
  { view: 'restore', title: 'Restore on the new PC', text: 'Pick a generation, preview the recovery, then approve the exact plan.', action: 'Restore' },
];

export function Home({ c, go }: { c: Ctx; go: (id: ViewId) => void }) {
  const unlocked = !!c.path.trim() && !!c.secret;
  return (
    <div className="home">
      <section className="probe">
        <h2>Your migration</h2>
        <ol className="steps">
          {steps.map((step, index) => (
            <li key={step.view} data-done={index === 0 && unlocked}>
              <span className="num" aria-hidden="true">{index + 1}</span>
              <div>
                <strong>{step.title}{index === 0 && unlocked ? ' — done' : ''}</strong>
                <p>{step.text}</p>
              </div>
              <button className={index === 0 && !unlocked ? 'primary' : undefined} onClick={() => go(step.view)}>{step.action}</button>
            </li>
          ))}
        </ol>
      </section>
      <div className="stack">
        <section className="probe">
          <h2>Private by design</h2>
          <ul className="facts">
            <li><Icon name="check" /><div><strong>Local only</strong><span>No cloud service, account or telemetry.</span></div></li>
            <li><Icon name="check" /><div><strong>Encrypted</strong><span>Repositories are password-encrypted, with an optional offline recovery key.</span></div></li>
            <li><Icon name="check" /><div><strong>Verified</strong><span>Every generation can be verified object by object, and restores are previewed first.</span></div></li>
          </ul>
        </section>
        <section className="probe">
          <h2>Development build — test data only</h2>
          <p>Use trusted, inactive folders. Current-user preference capture and approved restoration are available. This version does not capture full Windows profiles, application state or complete NTFS security metadata. Manual encrypted archive peer transfer is experimental. No existing destination file contents are overwritten. Ordinary Windows folder backups include creation and last-write timestamps.</p>
        </section>
      </div>
    </div>
  );
}
