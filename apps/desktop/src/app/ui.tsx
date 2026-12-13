import React, { useId, useRef, useState } from 'react';

export type TabItem = { id: string; label: string; content: React.ReactNode };

/**
 * In-view tabs with arrow-key navigation. Every panel stays mounted and only the active one is shown,
 * so work in progress in one tab (a preview, a typed path) survives a visit to another.
 */
export function ViewTabs({ items, label }: { items: TabItem[]; label: string }) {
  const [active, setActive] = useState(items[0].id);
  const base = useId();
  const refs = useRef<Record<string, HTMLButtonElement | null>>({});
  const move = (to: number) => {
    const next = items[(to + items.length) % items.length];
    setActive(next.id);
    refs.current[next.id]?.focus();
  };
  return (
    <>
      <div className="view-tabs" role="tablist" aria-label={label}>
        {items.map((item, index) => (
          <button
            key={item.id}
            ref={el => { refs.current[item.id] = el; }}
            role="tab"
            id={`${base}-tab-${item.id}`}
            aria-selected={active === item.id}
            aria-controls={`${base}-panel-${item.id}`}
            tabIndex={active === item.id ? 0 : -1}
            onClick={() => setActive(item.id)}
            onKeyDown={e => {
              if (e.key === 'ArrowRight') { e.preventDefault(); move(index + 1); }
              else if (e.key === 'ArrowLeft') { e.preventDefault(); move(index - 1); }
              else if (e.key === 'Home') { e.preventDefault(); move(0); }
              else if (e.key === 'End') { e.preventDefault(); move(items.length - 1); }
            }}
          >{item.label}</button>
        ))}
      </div>
      {items.map(item => (
        <div key={item.id} role="tabpanel" id={`${base}-panel-${item.id}`} aria-labelledby={`${base}-tab-${item.id}`} hidden={active !== item.id}>
          {item.content}
        </div>
      ))}
    </>
  );
}

export type Side = 'backup' | 'restore';

/** Chooses whether a feature captures from this PC or restores onto it. It lives in the view header. */
export function SideSwitch({ side, onChange }: { side: Side; onChange: (side: Side) => void }) {
  return (
    <div className="segmented" role="group" aria-label="Direction">
      <button aria-pressed={side === 'backup'} onClick={() => onChange('backup')}>Back up from this PC</button>
      <button aria-pressed={side === 'restore'} onClick={() => onChange('restore')}>Restore to this PC</button>
    </div>
  );
}
