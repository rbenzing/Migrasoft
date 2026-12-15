// Runs when Claude Code starts a subagent (the SubagentStart hook in
// .claude/settings.json). Some kinds of subagent are started without the
// project's instructions, so this hands each one the pointer to AGENTS.md and
// the table that says which document to read for which task.
//
// The table is read from AGENTS.md when the hook runs, so that it is written
// in one place only. It prints one JSON object and changes nothing.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const HEADING = '## Read before you work';

/** The section of AGENTS.md under `HEADING`, or nothing if it cannot be read. */
function documentTable() {
  try {
    const text = readFileSync(join(root, 'AGENTS.md'), 'utf8').replace(/\r\n/g, '\n');
    const start = text.indexOf(`\n${HEADING}\n`);
    if (start < 0) return '';
    const body = text.slice(start + HEADING.length + 2);
    const end = body.indexOf('\n## ');
    return (end < 0 ? body : body.slice(0, end)).trim();
  } catch {
    return '';
  }
}

const table = documentTable();
const context = [
  `This repository (${root}) has instructions for agents in AGENTS.md at its root.`,
  'If your task touches its code, tests or documents, read AGENTS.md before you start and follow its rules.',
  'In particular: do not change this PC\'s real settings, desktop or registry, and report what you ran and what you did not.',
  table && `Paths below are relative to the repository root.\n\n${HEADING}\n\n${table}`,
].filter(Boolean).join('\n');

process.stdout.write(JSON.stringify({
  hookSpecificOutput: { hookEventName: 'SubagentStart', additionalContext: context },
}));
