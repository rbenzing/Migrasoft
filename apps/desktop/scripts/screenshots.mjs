// Regenerates the README screenshots in docs/screenshots with `npm run screenshots`.
// The pictures come from the real interface with mocked native commands and sample data.
import {spawnSync} from 'node:child_process';
const run=spawnSync('npx',['playwright','test','tests/screenshots.spec.ts','--reporter=list'],{stdio:'inherit',shell:true,env:{...process.env,MIGRASOFT_SCREENSHOTS:'1'}});
process.exit(run.status??1);
