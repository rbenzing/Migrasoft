# CLAUDE.md

The instructions for every coding agent are in AGENTS.md, imported here so that there is one copy.

@AGENTS.md

## Claude Code only

- This file, and so AGENTS.md, is loaded for the main session and for most subagents. The Explore and Plan agents are started without it.
- To cover those, `.claude/settings.json` has a `SubagentStart` hook. It runs `.claude/hooks/subagent-docs.mjs`, which gives every subagent the pointer to AGENTS.md and its table of which document to read for which task. The hook prints text and changes nothing.
- The hook does not replace a good brief. Still name the documents a subagent must read, as AGENTS.md says under "Starting a subagent".
