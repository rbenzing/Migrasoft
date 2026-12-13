import {test} from '@playwright/test';
import type {Page} from '@playwright/test';
import {resolve} from 'node:path';
import {summary,openWithMockIpc,goTo,openTab} from './mock-ipc';

// Produces the README screenshots: `npm run screenshots`. Skipped otherwise, so that ordinary test runs never
// rewrite the committed images. Every picture is the real application window at its default size (1280x800),
// driven through mocked native commands with the sample data of mock-ipc.ts; nothing is backed up, restored or sent.
test.skip(!process.env.MIGRASOFT_SCREENSHOTS,'run through npm run screenshots');

const folder=resolve('..','..','docs','screenshots');
const password=(page:Page)=>page.getByLabel('Repository password',{exact:true});

/** Opens the sample repository so that the header chip reads Unlocked, as it would during real use. */
async function unlock(page:Page){
  await goTo(page,'Repository');
  await page.getByLabel('Absolute repository folder path').fill('E:\\Migrasoft\\Repository');
  await password(page).fill('correct horse battery staple');
  await page.getByRole('button',{name:'Unlock repository'}).click();
  await page.getByRole('status').filter({hasText:'Repository unlocked'}).waitFor();
}
async function chooseGeneration(page:Page){
  await page.getByRole('button',{name:'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
}

const screens:{name:string;steps:(page:Page)=>Promise<void>}[]=[
  {name:'home',steps:async page=>{await unlock(page);await goTo(page,'Home');}},
  {name:'backup',steps:async page=>{
    await unlock(page);await goTo(page,'Back up');
    await page.getByLabel('Absolute source folder path').fill('C:\\Users\\Alex\\Documents');
    await page.getByRole('button',{name:'Create backup generation'}).click();
    await page.getByRole('status').filter({hasText:'Backup committed'}).waitFor();}},
  {name:'recovery',steps:async page=>{
    await unlock(page);await goTo(page,'Restore');await chooseGeneration(page);await openTab(page,'Selective recovery');
    await page.getByLabel('Dedicated recovery destination').fill('C:\\Recovered');
    await page.getByLabel('Recovery selection',{exact:false}).fill('Documents');
    await page.getByRole('button',{name:'Preview selective recovery'}).click();
    await page.getByText('1 hard-link group will be preserved',{exact:false}).waitFor();}},
  {name:'settings',steps:async page=>{
    await unlock(page);await goTo(page,'Settings');
    await page.getByRole('button',{name:'Restore to this PC',exact:true}).click();await chooseGeneration(page);
    await page.getByRole('button',{name:'Review settings coverage with selected backup'}).click();
    await page.getByText('Vertical wheel lines').waitFor();}},
  {name:'peer',steps:async page=>{
    await goTo(page,'Peer transfer');
    await page.getByLabel('Receiver local IPv4').fill('169.254.10.20');
    await page.getByLabel('Expected sender IPv4').fill('169.254.10.21');
    await page.getByLabel('New destination .migra file').fill('C:\\Migrasoft\\received.migra');}},
];

for(const scheme of ['light','dark'] as const){
  for(const screen of screens){
    test(`${screen.name} ${scheme}`,async({page})=>{
      await openWithMockIpc(page);await page.setViewportSize({width:1280,height:800});await page.emulateMedia({colorScheme:scheme});
      await screen.steps(page);
      await page.evaluate(()=>(document.activeElement as HTMLElement|null)?.blur()); // no focus ring in the picture
      await page.mouse.move(0,0);
      await page.waitForTimeout(300); // let the view's short entrance animation finish
      await page.screenshot({path:resolve(folder,`${screen.name}-${scheme}.png`)});
    });
  }
}
