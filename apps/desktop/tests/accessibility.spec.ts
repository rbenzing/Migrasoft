import {test,expect} from '@playwright/test';
import type {Locator,Page} from '@playwright/test';
import {accessibilityViolations} from './axe';
import {goTo,openTab,openWithMockIpc,summary} from './mock-ipc';

// Automated WCAG 2.1 A and AA checks for every sidebar view, and every in-view tab of it, in both colour schemes,
// with mocked native IPC. workflows.spec.ts runs the same check after each workflow, which covers result states.
// Axe finds only part of the possible problems; it does not replace a manual keyboard and screen-reader review.

type Step=(page:Page)=>Promise<void>;
type Layout={view:string;tabs?:string[];directional?:boolean};

// One entry per sidebar item (the Advanced group is opened by goTo). Tabs are listed in the order the app shows them.
const layouts:Layout[]=[
  {view:'Home'},
  {view:'Repository'},
  {view:'Back up',tabs:['Folder','Windows folders','Snapshot (VSS)']},
  {view:'Restore',tabs:['Restore folder','Selective recovery','Step by step','Portable archive']},
  {view:'Settings',directional:true},
  {view:'Applications',tabs:['Application list','Offline installers','Installer trust'],directional:true},
  {view:'Developer tools',tabs:['Git','SQLite','Docker','Export bundles'],directional:true},
  {view:'Peer transfer'},
  {view:'Retention'},
  {view:'Audit and compare',tabs:['Repository audit','Compare generations','Browse a backup']},
  {view:'This PC',tabs:['Windows and apps','File or folder','Profile identity','Privileges','Change journal','Snapshot volumes']},
  {view:'Permissions',directional:true},
  {view:'Hyper-V',directional:true},
  {view:'WSL',directional:true},
  {view:'MSI installation',tabs:['One package','Batch']},
  {view:'Protected recovery',tabs:['One file','A tree']},
  {view:'Profile merge'},
  {view:'Elevated worker'},
];

const restoreDirection:Step=async page=>{await page.getByRole('button',{name:'Restore to this PC',exact:true}).click();};
const states:{name:string;steps:Step}[]=[];
for(const {view,tabs,directional} of layouts){
  const sides=directional?[{label:' (back up)',steps:async()=>{}},{label:' (restore)',steps:restoreDirection}]:[{label:'',steps:async()=>{}}];
  for(const side of sides){
    for(const tab of tabs??[undefined]){
      states.push({name:view+side.label+(tab?` / ${tab}`:''),steps:async page=>{await goTo(page,view);await side.steps(page);if(tab)await openTab(page,tab);}});
    }
  }
}

// States that only exist after the user acts: an unlocked repository, a chosen generation, a result and an error.
const unlock:Step=async page=>{
  await goTo(page,'Repository');
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  await page.getByLabel('Repository password',{exact:true}).fill('fixture password');
  await page.getByRole('button',{name:'Unlock repository'}).click();
  await expect(page.getByRole('status')).toContainText('Repository unlocked');
};
const chooseGeneration:Step=async page=>{
  await page.getByRole('button',{name:'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
};
const preparedInvitation:Step=async page=>{
  await goTo(page,'Peer transfer');
  await page.getByLabel('Receiver local IPv4').fill('169.254.10.20');
  await page.getByLabel('Expected sender IPv4').fill('169.254.10.21');
  await page.getByLabel('New destination .migra file').fill('C:\\Test\\received.migra');
  await page.getByLabel('I approve one archive',{exact:false}).check();
  await page.getByRole('button',{name:'Prepare invitation'}).click();
  await expect(page.getByLabel('Invitation code')).toBeVisible();
};
states.push(
  {name:'Repository (unlocked)',steps:unlock},
  {name:'Restore (unlocked, generation chosen)',steps:async page=>{await unlock(page);await goTo(page,'Restore');await chooseGeneration(page);await page.getByRole('button',{name:'Verify selected generation'}).click();await expect(page.getByRole('status')).toContainText('Verified');}},
  {name:'Back up / Folder (result)',steps:async page=>{await unlock(page);await goTo(page,'Back up');await page.getByLabel('Absolute source folder path').fill('C:\\FixtureData');await page.getByRole('button',{name:'Create backup generation'}).click();await expect(page.getByRole('status')).toContainText('Backup committed');}},
  {name:'This PC / Windows and apps (result)',steps:async page=>{await goTo(page,'This PC');await page.getByRole('button',{name:'Scan installed applications'}).click();await expect(page.getByText('Fixture Editor')).toBeVisible();}},
  {name:'Repository (new recovery key shown)',steps:async page=>{await goTo(page,'Repository');await page.getByLabel('Absolute repository folder path').fill('E:\\NewRepository');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Generate offline recovery key').check();await page.getByRole('button',{name:'Create encrypted repository'}).click();await expect(page.getByText('Save this recovery key now')).toBeVisible();}},
  {name:'Peer transfer (invitation prepared)',steps:preparedInvitation},
  {name:'This PC / Windows and apps (error)',steps:async page=>{await goTo(page,'This PC');await page.getByRole('button',{name:'Scan Windows and profiles'}).click();await expect(page.getByRole('status')).toContainText('Operation failed');}},
);

for(const scheme of ['light','dark'] as const){
  for(const state of states){
    test(`accessibility ${scheme}: ${state.name}`,async({page})=>{
      await page.setViewportSize({width:1280,height:800});
      await page.emulateMedia({colorScheme:scheme});
      await openWithMockIpc(page);
      await state.steps(page);
      await page.mouse.move(0,0); // a resting pointer would add a hover state to whatever was clicked last; hover states are checked below
      expect(await accessibilityViolations(page)).toEqual([]);
    });
  }
}

// Hover changes the colours of every kind of control, so each kind is hovered once.
const hovers:{name:string;steps:Step;target:(page:Page)=>Locator}[]=[
  {name:'sidebar item',steps:async page=>{await goTo(page,'Repository');},target:page=>page.getByRole('navigation',{name:'Main'}).getByRole('button',{name:'Restore',exact:true})},
  {name:'repository chip',steps:async page=>{await goTo(page,'Repository');},target:page=>page.getByRole('button',{name:/ · Locked$/})},
  {name:'inactive tab',steps:async page=>{await goTo(page,'Back up');},target:page=>page.getByRole('tab',{name:'Windows folders',exact:true})},
  {name:'default button',steps:async page=>{await goTo(page,'This PC');},target:page=>page.getByRole('button',{name:'Scan installed applications'})},
  {name:'primary button',steps:async page=>{await goTo(page,'Repository');await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');},target:page=>page.getByRole('button',{name:'Unlock repository'})},
  {name:'danger button',steps:preparedInvitation,target:page=>page.getByRole('button',{name:'Discard invitation'})},
];
for(const scheme of ['light','dark'] as const){
  for(const hover of hovers){
    test(`accessibility ${scheme}: hovered ${hover.name}`,async({page})=>{
      await page.setViewportSize({width:1280,height:800});
      await page.emulateMedia({colorScheme:scheme});
      await openWithMockIpc(page);
      await hover.steps(page);
      await hover.target(page).hover();
      expect(await accessibilityViolations(page)).toEqual([]);
    });
  }
}
