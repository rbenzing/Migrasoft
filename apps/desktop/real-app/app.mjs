// Uses the real Migrasoft program through its own window, and checks what it did.
//
// The browser tests in ../tests replace the program's commands with sample data, so
// they cannot find a fault in the real program. This script starts the program,
// connects to its window and uses it as a person would.
//
//   node real-app/app.mjs files <folder> [--large <GiB>]    make a folder of test files
//   node real-app/app.mjs list <folder> <list.json>         record every file in a folder
//   node real-app/app.mjs same <list.json> <folder>         check a folder against a record
//   node real-app/app.mjs backup --app <exe> --folder <folder> --drive <E:>
//                         [--password <password>] [--settings] [--evidence <folder>]
//   node real-app/app.mjs restore --app <exe> --into <folder> [--backup <name>]
//                         [--password <password>] [--apply-settings] [--evidence <folder>]
//   node real-app/app.mjs install <installer>               only where CI is set
//   node real-app/app.mjs uninstall                         only where CI is set
//
// `backup` carries only the folder it is given, never a profile. `restore` leaves
// Windows settings alone unless --apply-settings is given. That option, `install`
// and `uninstall` change the PC they run on, so they are refused unless the CI
// environment variable is set.
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomFillSync } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const PORT = 9333;
const INSTALLED = 'C:\\Program Files\\Migrasoft';
const UNINSTALL_KEY = 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Migrasoft';
const MIB = 1024 * 1024;
/** How long a backup or a restore may take. */
const LONG = 60 * 60 * 1000;

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

/**
 * Says something on the job's summary page as well, where a CI job runs this: what a
 * run showed can then be read without downloading the job's log.
 */
function note(kind, text) {
  console.log(text);
  if (process.env.GITHUB_ACTIONS) console.log(`::${kind}::${text.replace(/%/g, '%25').replace(/\r?\n/g, '%0A')}`);
}

/** Splits the arguments into the words and the `--name value` options. */
function read(args, flags) {
  const words = [];
  const options = {};
  for (let i = 0; i < args.length; i += 1) {
    if (!args[i].startsWith('--')) words.push(args[i]);
    else if (flags.includes(args[i])) options[args[i].slice(2)] = true;
    else if (i + 1 < args.length) options[args[i].slice(2)] = args[(i += 1)];
    else throw new Error(`${args[i]} needs a value.`);
  }
  return { words, options };
}

function need(options, name) {
  if (!options[name]) throw new Error(`--${name} is needed.`);
  return options[name];
}

function onlyInCi(what) {
  if (!process.env.CI) throw new Error(`${what} changes the PC it runs on, so it runs only where CI is set.`);
}

// --- Test files ---

/** Makes a folder of files of the kinds a profile holds. `largeGiB` adds one file of that size. */
function makeFiles(folder, largeGiB) {
  if (fs.existsSync(folder)) throw new Error(`${folder} is already there.`);
  const put = (name, content) => {
    const file = path.join(folder, name);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
    return file;
  };
  put('notes.txt', 'remember the milk\r\n');
  put('empty.txt', '');
  fs.mkdirSync(path.join(folder, 'An empty folder'));
  put('Photos/holiday 2019 (1).bin', randomFillSync(Buffer.alloc(3 * MIB)));
  put('Documents/Ünïcödé 文件 名前/naïve résumé.txt', 'accents and other scripts: é ü 文\n');
  put('Documents/a report that compresses.txt', 'The same line, many times over.\n'.repeat(60_000));
  for (let i = 1; i <= 200; i += 1) put(`Many small files/${String(i).padStart(3, '0')}.txt`, `file ${i}\n`);
  // Deeper than the 260 characters at which older programs stop.
  const deep = Array.from({ length: 12 }, (_, i) => `a folder with a long name ${i + 1}`).join('/');
  put(`Deep/${deep}/at the bottom.txt`, 'still here\n');
  const old = put('Old/from 2001.txt', 'an old file\n');
  const then = new Date('2001-02-03T04:05:06Z');
  fs.utimesSync(old, then, then);
  fs.chmodSync(put('Read only/do not change.txt', 'read only\n'), 0o444);
  if (largeGiB > 0) {
    // One file, not many: larger than a FAT32 drive can hold as a single file.
    const file = path.join(folder, 'Large', 'one large file.bin');
    fs.mkdirSync(path.dirname(file));
    const out = fs.openSync(file, 'w');
    const block = Buffer.alloc(16 * MIB);
    // Random, so that it does not compress and the backup is as large as the file.
    for (let left = Math.round(largeGiB * 1024 * MIB); left > 0; left -= block.length) {
      randomFillSync(block);
      fs.writeSync(out, block, 0, Math.min(block.length, left));
    }
    fs.closeSync(out);
  }
}

function sha256(file) {
  const hash = createHash('sha256');
  const from = fs.openSync(file, 'r');
  const block = Buffer.alloc(4 * MIB);
  for (let got = fs.readSync(from, block); got > 0; got = fs.readSync(from, block)) hash.update(block.subarray(0, got));
  fs.closeSync(from);
  return hash.digest('hex');
}

/** Every folder and file below `folder`, with what a restore has to bring back. */
function list(folder) {
  const found = [];
  const walk = (inside, prefix) => {
    const entries = fs.readdirSync(inside, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1));
    for (const entry of entries) {
      const full = path.join(inside, entry.name);
      const name = prefix + entry.name;
      if (entry.isDirectory()) {
        found.push({ name, folder: true });
        walk(full, `${name}/`);
      } else {
        const about = fs.statSync(full, { bigint: true });
        found.push({
          name,
          bytes: Number(about.size),
          sha256: sha256(full),
          modified: about.mtimeNs.toString(),
          readOnly: (about.mode & 0o200n) === 0n,
        });
      }
    }
  };
  walk(folder, '');
  return found;
}

/** Throws unless `folder` holds exactly what the record says, and says what differs. */
function same(recordFile, folder) {
  const expected = JSON.parse(fs.readFileSync(recordFile, 'utf8'));
  const actual = new Map(list(folder).map(item => [item.name, item]));
  const differences = [];
  for (const item of expected) {
    const here = actual.get(item.name);
    actual.delete(item.name);
    if (!here) {
      differences.push(`missing: ${item.name}`);
      continue;
    }
    for (const what of ['folder', 'bytes', 'sha256', 'modified', 'readOnly']) {
      if (item[what] !== here[what]) differences.push(`${what} of ${item.name}: was ${item[what]}, is ${here[what]}`);
    }
  }
  for (const name of actual.keys()) differences.push(`not in the record: ${name}`);
  if (differences.length > 0) {
    throw new Error(`${folder} differs from ${recordFile} in ${differences.length} ways:\n${differences.slice(0, 40).join('\n')}`);
  }
  const files = expected.filter(item => !item.folder);
  const bytes = files.reduce((sum, item) => sum + item.bytes, 0);
  note('notice', `${folder} is the same as recorded: ${files.length} files in ${expected.length - files.length} folders, ${bytes} bytes.`);
}

// --- The program's window ---

async function connect() {
  let problem;
  for (let tries = 0; tries < 120; tries += 1) {
    try {
      const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      const page = browser.contexts()[0]?.pages()[0];
      if (page) return { browser, page };
      await browser.close();
    } catch (failed) {
      problem = failed;
    }
    await sleep(500);
  }
  throw new Error(`The program's window did not open. ${problem?.message ?? ''}`);
}

/** Starts the program, hands its window to `use`, and closes it as its close button would. */
async function withWindow(exe, evidence, use) {
  if (!fs.existsSync(exe)) throw new Error(`${exe} is not there.`);
  const program = spawn(exe, [], {
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
    stdio: 'ignore',
  });
  let running = true;
  program.on('exit', () => {
    running = false;
  });
  let browser;
  try {
    const window = await connect();
    browser = window.browser;
    const { page } = window;
    page.setDefaultTimeout(30_000);
    // What the screen showed when something went wrong is the first thing to know.
    const shown = () => page.locator('body').innerText().then(text => text.replace(/\n+/g, ' | ').slice(0, 1500), () => '');
    const errors = [];
    page.on('console', said => said.type() === 'error' && errors.push(said.text()));
    page.on('pageerror', failed => errors.push(failed.message));
    await page.getByRole('heading', { name: 'Move to a new PC' }).waitFor({ timeout: 60_000 });
    try {
      await use(page);
    } catch (failed) {
      failed.message += `\nThe window showed: ${await shown()}`;
      throw failed;
    } finally {
      if (evidence) {
        fs.mkdirSync(evidence, { recursive: true });
        await page.screenshot({ path: path.join(evidence, `${Date.now()}.png`) }).catch(() => {});
      }
    }
    if (errors.length > 0) throw new Error(`The window reported errors:\n${errors.join('\n')}`);
  } finally {
    await browser?.close().catch(() => {});
    // Only ever the program started here, by its own process id.
    if (running) spawnSync('taskkill', ['/PID', String(program.pid)]);
    for (let waited = 0; running && waited < 20_000; waited += 250) await sleep(250);
    if (running) {
      spawnSync('taskkill', ['/PID', String(program.pid), '/T', '/F']);
      console.error('The program did not close when asked, and was stopped.');
      process.exitCode = 1;
    }
  }
}

const next = page => page.getByRole('button', { name: 'Next' }).click();

/** What the result screen says. */
async function result(page, evidence, name) {
  const said = await page.locator('main').innerText();
  note('notice', said.replace(/\n+/g, ' | '));
  if (evidence) {
    fs.mkdirSync(evidence, { recursive: true });
    fs.writeFileSync(path.join(evidence, `${name}.txt`), said);
  }
  return said;
}

function mustSay(said, wanted) {
  if (!said.includes(wanted)) throw new Error(`The result does not say "${wanted}".`);
}

/** The test files are all ones that can be carried, so anything left out is a fault. */
function mustCarryEverything(said) {
  if (/items? (was|were) skipped|not restored|Not applied|Stopped part-way|Not set\.|not put back|Not in the backup/.test(said)) {
    throw new Error('It finished, but the result says that something was left out.');
  }
}

async function backUp(page, options) {
  const drive = need(options, 'drive').slice(0, 2).toUpperCase();
  await page.getByRole('button', { name: 'Back up this PC' }).click();
  await page.getByLabel('Folder to add').waitFor();
  // Only the test folder: never the profile of whoever runs this.
  for (const box of await page.getByRole('checkbox').all()) {
    if (await box.isChecked()) await box.uncheck();
  }
  await page.getByLabel('Folder to add').fill(path.resolve(need(options, 'folder')));
  await page.getByRole('button', { name: 'Add folder' }).click();
  await next(page);
  await page.getByRole('heading', { name: 'Which applications should be preserved?' }).waitFor();
  await page.getByText('Looking for installed applications…').waitFor({ state: 'hidden' });
  await next(page);
  await page.getByRole('heading', { name: 'Carry your Windows settings?' }).waitFor();
  await page.getByText(/settings?: \d+ set for you/).waitFor();
  await page.getByRole('checkbox', { name: /Carry Windows settings/ }).setChecked(Boolean(options.settings));
  await next(page);
  await page.getByRole('heading', { name: 'Where should the backup go?' }).waitFor();
  await page.getByRole('radio', { name: new RegExp(`\\(${drive}\\)`) }).check();
  if (options.password) {
    await page.getByLabel('Password', { exact: true }).fill(options.password);
    await page.getByLabel('Password again').fill(options.password);
  } else {
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
  }
  await page.getByRole('button', { name: 'Start backup' }).click();
  await page.getByRole('heading', { name: /The backup (is complete|was stopped|did not finish)/ }).waitFor({ timeout: LONG });
  // The report is saved a moment after the result shows.
  await page.getByText(/Saved as|could not be saved/).waitFor().catch(() => {});
  const said = await result(page, options.evidence, 'backup result');
  mustSay(said, 'The backup is complete');
  mustSay(said, 'Read back from the drive and found whole.');
  mustSay(said, options.password ? 'Encrypted with your password' : 'Not encrypted');
  mustSay(said, 'Migrasoft backup report');
  mustCarryEverything(said);
}

async function restore(page, options) {
  const into = path.resolve(need(options, 'into'));
  if (fs.existsSync(into)) throw new Error(`${into} is already there.`);
  await page.getByRole('button', { name: 'Restore to this PC' }).click();
  await page.getByText('Looking on your drives…').waitFor({ state: 'hidden' });
  // The newest backup found is chosen unless another is named.
  if (options.backup) await page.getByRole('radio', { name: options.backup }).check();
  if (options.password) await page.getByRole('textbox', { name: 'Password' }).fill(options.password);
  await page.getByRole('button', { name: 'Open backup' }).click();
  await page.getByRole('heading', { name: 'What should be put back?' }).waitFor({ timeout: 120_000 });
  await page.getByLabel('Put into').fill(into);
  const settings = page.getByRole('checkbox', { name: /Apply Windows settings/ });
  if (options['apply-settings']) await settings.check();
  else if ((await settings.count()) > 0) await settings.uncheck();
  console.log(`\n${await page.locator('main').innerText()}\n`);
  await page.getByRole('button', { name: 'Start restore' }).click();
  await page.getByRole('heading', { name: /The restore (is complete|was stopped|did not finish)/ }).waitFor({ timeout: LONG });
  await page.getByText(/Saved as|could not be saved/).waitFor().catch(() => {});
  const said = await result(page, options.evidence, 'restore result');
  mustSay(said, 'The restore is complete');
  mustSay(said, 'Migrasoft restore report');
  mustCarryEverything(said);
  if (options['apply-settings']) mustSay(said, 'Windows settings');
}

// --- The installer ---

const uninstallEntry = () => spawnSync('reg', ['query', UNINSTALL_KEY, '/v', 'DisplayVersion'], { encoding: 'utf8' });

function install(installer) {
  onlyInCi('Installing');
  const ran = spawnSync(path.resolve(installer), ['/S'], { stdio: 'inherit' });
  if (ran.status !== 0) throw new Error(`The installer ended with ${ran.status ?? ran.error?.message}.`);
  const exe = path.join(INSTALLED, 'migrasoft.exe');
  if (!fs.existsSync(exe)) throw new Error(`The installer ran, but ${exe} is not there.`);
  const entry = uninstallEntry();
  if (entry.status !== 0) throw new Error('The installer ran, but Windows does not list Migrasoft as installed.');
  const { version } = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  if (!entry.stdout.includes(version)) throw new Error(`Windows lists another version than ${version}:\n${entry.stdout}`);
  note('notice', `Installed Migrasoft ${version} in ${INSTALLED}.`);
}

async function uninstall() {
  onlyInCi('Uninstalling');
  const ran = spawnSync(path.join(INSTALLED, 'uninstall.exe'), ['/S'], { stdio: 'inherit' });
  if (ran.status !== 0) throw new Error(`The uninstaller ended with ${ran.status ?? ran.error?.message}.`);
  // It finishes its work from a copy of itself, after it has returned.
  for (let waited = 0; fs.existsSync(INSTALLED) && waited < 60_000; waited += 500) await sleep(500);
  if (fs.existsSync(INSTALLED)) throw new Error(`${INSTALLED} is still there: ${fs.readdirSync(INSTALLED).join(', ')}`);
  if (uninstallEntry().status === 0) throw new Error('Windows still lists Migrasoft as installed.');
  note('notice', `Uninstalled: ${INSTALLED} and its entry in Windows are gone.`);
}

// --- ---

async function main() {
  const [command, ...rest] = process.argv.slice(2);
  const { words, options } = read(rest, ['--settings', '--apply-settings']);
  switch (command) {
    case 'files':
      makeFiles(path.resolve(words[0]), Number(options.large ?? 0));
      break;
    case 'list':
      fs.writeFileSync(words[1], JSON.stringify(list(path.resolve(words[0])), null, 1));
      break;
    case 'same':
      same(words[0], path.resolve(words[1]));
      break;
    case 'backup':
      await withWindow(need(options, 'app'), options.evidence, page => backUp(page, options));
      break;
    case 'restore':
      if (options['apply-settings']) onlyInCi('Applying Windows settings');
      await withWindow(need(options, 'app'), options.evidence, page => restore(page, options));
      break;
    case 'install':
      install(words[0]);
      break;
    case 'uninstall':
      await uninstall();
      break;
    default:
      throw new Error('Say what to do: files, list, same, backup, restore, install or uninstall. See the top of this file.');
  }
}

main().catch(failed => {
  note('error', `FAILED: ${failed.message}`);
  process.exitCode = 1;
});
