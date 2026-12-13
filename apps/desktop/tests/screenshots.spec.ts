import {test} from '@playwright/test';
import type {Page} from '@playwright/test';
import {resolve} from 'node:path';
import {summary,openWithMockIpc} from './mock-ipc';

// Produces the README screenshots: `npm run screenshots`. Skipped otherwise, so that ordinary test runs never
// rewrite the committed images. Every picture is the real interface driven through mocked native commands with
// the sample data of mock-ipc.ts; no backup, restore or transfer is performed.
test.skip(!process.env.MIGRASOFT_SCREENSHOTS,'run through npm run screenshots');

const folder=resolve('..','..','docs','screenshots');
const password=(page:Page)=>page.getByLabel('Repository password',{exact:true});
async function repository(page:Page){await page.getByLabel('Absolute repository folder path').fill('E:\\Migrasoft\\Repository');await password(page).fill('correct horse battery staple');}
async function chooseGeneration(page:Page){await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await password(page).fill('correct horse battery staple');}

const screens:{name:string;keep:string[];until?:string;steps:(page:Page)=>Promise<void>}[]=[
  {name:'backup',keep:['Encrypted repository','1. Create repository','2. Back up a folder','Operation status'],steps:async page=>{
    await repository(page);await page.getByLabel('Absolute source folder path').fill('C:\\Users\\Alex\\Documents');
    await page.getByRole('button',{name:'Create backup generation'}).click();await page.getByRole('status').filter({hasText:'Backup committed'}).waitFor();}},
  {name:'recovery',keep:['Backup generations','Operation status'],until:'Execute approved recovery',steps:async page=>{
    await page.getByRole('button',{name:'Restore / verify'}).click();await repository(page);await chooseGeneration(page);
    await page.getByLabel('Dedicated recovery destination').fill('C:\\Recovered');await page.getByLabel('Recovery selection',{exact:false}).fill('Documents');
    await page.getByRole('button',{name:'Preview selective recovery'}).click();await page.getByText('1 hard-link group will be preserved',{exact:false}).waitFor();}},
  {name:'settings',keep:['Windows preferences','Operation status'],steps:async page=>{
    await page.getByRole('button',{name:'Restore / verify'}).click();await repository(page);await chooseGeneration(page);
    await page.getByRole('button',{name:'Review settings coverage with selected backup'}).click();await page.getByText('Vertical wheel lines').waitFor();}},
  {name:'applications',keep:['System and application inventory','Operation status'],steps:async page=>{
    await page.getByRole('button',{name:'App inventory'}).click();await page.getByRole('button',{name:'Scan installed applications'}).click();await page.getByText('Fixture Editor').waitFor();}},
  {name:'peer',keep:['Transfer an encrypted archive','Operation status'],steps:async page=>{
    await page.getByRole('button',{name:'Peer transfer'}).click();await page.getByLabel('Receiver local IPv4').fill('169.254.10.20');
    await page.getByLabel('Expected sender IPv4').fill('169.254.10.21');await page.getByLabel('New destination .migra file').fill('C:\\Migrasoft\\received.migra');}},
];

for(const scheme of ['light','dark'] as const){
  for(const screen of screens){
    test(`${screen.name} ${scheme}`,async({page})=>{
      await openWithMockIpc(page);await page.setViewportSize({width:1000,height:740});await page.emulateMedia({colorScheme:scheme});
      await screen.steps(page);
      // Show only the cards that belong to this picture: each tab is one long scroll of every workflow.
      await page.evaluate(keep=>{
        for(const card of document.querySelectorAll<HTMLElement>('main > section.probe,main > section.notice')){
          const title=card.querySelector('h1,h2,h3,strong')?.textContent??'';
          if(!keep.some(k=>title.startsWith(k)))card.style.display='none';
        }
      },screen.keep);
      await page.evaluate(()=>(document.activeElement as HTMLElement|null)?.blur()); // no focus ring in the picture
      const path=resolve(folder,`${screen.name}-${scheme}.png`);
      // A long card may be cut after the control that ends the story of the picture.
      const end=screen.until?await page.getByRole('button',{name:screen.until}).evaluate(button=>button.getBoundingClientRect().bottom+window.scrollY):null;
      if(end)await page.screenshot({path,clip:{x:0,y:0,width:1000,height:Math.ceil(end)+24},fullPage:true});
      else await page.screenshot({path,fullPage:true});
    });
  }
}
