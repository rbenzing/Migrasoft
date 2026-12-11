import {test,expect} from '@playwright/test';
const summary={id:'a'.repeat(32),timestamp:1700000000,files:2,directories:1,bytes:13};
test.beforeEach(async({page})=>{await page.addInitScript(({summary})=>{Object.defineProperty(window,'__TAURI_INTERNALS__',{value:{invoke:async(cmd:string,args?:{id?:string|null;sources?:string[];components?:boolean;source?:string;path?:string;approval?:string;confirmed?:boolean;baseline?:string;mapping?:string;location?:string;choices?:{source_sid:string;destination_sid:string}[]})=>{if(cmd==='review_windows_settings')return {build:26100,archive_schema:args?.id?3:null,captured_rules:41,writable_rules:29,rows:[{id:'mouse.scroll_amount',label:'Vertical wheel lines',location:'Bluetooth & devices > Mouse',disposition:'restorable',applicability:'available',action:'Compare the backup with this PC.',setting_id:'mouse.wheel_lines',local_value:4294967295,archived_value:args?.id?3:null},{id:'touch_feedback.indicator',label:'Touch contact feedback',location:'Accessibility > Mouse pointer and touch',disposition:'restorable',applicability:'hardware_unavailable',action:'Review the destination.',setting_id:'touch.feedback',local_value:null,archived_value:null},{id:'credentials.profile',label:'Wi-Fi profiles',location:'Network & internet > Wi-Fi',disposition:'other_workflow',applicability:'needs_review',action:'Use an administrator-approved profile.',setting_id:null,local_value:null,archived_value:null}]};if(cmd==='preview_folder_snapshot')return {locations:{source:{path:args?.sources?.[0],volume:'Source NTFS'},destination:{path:args?.path,volume:'Repository NTFS'}},sources:args?.sources?.map((path,index)=>({path,volume:index===0?'Source NTFS':'Additional NTFS'})),components:args?.components,approval:'vss-fixture-approval'};if(cmd==='create_folder_snapshot'){if(args?.approval!=='vss-fixture-approval'||args.confirmed!==true)throw new Error('Missing snapshot approval');return {generation:summary};}if(cmd==='preview_journal_status')return {drive:'C',serial:'1234ABCD',volume:'fixture NTFS volume',approval:'e'.repeat(64)};if(cmd==='query_journal_status')return {journal_id:'18446744073709551614',first:'0',next:'70',lowest_valid:'0',maximum_size:'65536'};if(cmd==='preview_vscode_restore')return {destination:'C:\\Users\\Lab\\AppData\\Roaming\\Code\\User\\settings.json',items:['editor.tabSize = 2'],omitted:1,status:'ready',approval:'b'.repeat(64)};if(cmd==='apply_vscode_restore')return {destination:'C:\\Users\\Lab\\AppData\\Roaming\\Code\\User\\settings.json',items:['editor.tabSize = 2'],omitted:1,status:'restored',approval:'b'.repeat(64)};if(cmd==='load_docker_image')return {image_id:'sha256:'+'a'.repeat(64),normalized_archive:'C:\\DockerRecovery\\untagged.tar',registered:true,review:{source_sha256:'b'.repeat(64),layers:1,layer_bytes:1024}};if(cmd==='snapshot_preflight'){const source={path:'C:\\Fixture',volume:'volume-a',relative:'Fixture',filesystem:'NTFS',serial:1,file_index:'2',drive_type:3};return {source,destination:{...source,path:'E:\\FixtureRepo',volume:'volume-b',serial:2},candidate:true,note:'Candidate only. No snapshot created.'};}if(cmd==='preview_acl_tree_restore')return {generation:summary.id,destination:'C:\\Users\\Fixture\\TreeRecovery',source_owner:'S-1-5-21-1-2-3-1001',source_group:'S-1-5-21-1-2-3-513',destination_owner:'S-1-5-21-4-5-6-1002',destination_group:'S-1-5-21-4-5-6-513',files:2,directories:1,bytes:13,administrator_files:0,permissions:[{path:['Tree','fixture.txt'],entries:[{kind:'allow',flags:0,mask:'0x00120089',trustee:'S-1-5-18'}]}],approval:'d'.repeat(64)};if(cmd==='restore_acl_tree')return {destination:'C:\\Users\\Fixture\\TreeRecovery',files:2,permissions_verified:true,content_verified:true};if(cmd==='preview_acl_file_restore')return {generation:summary.id,source:['Tree','fixture.txt'],destination:'C:\\Users\\Fixture\\PrivateRecovery',source_owner:'S-1-5-21-1-2-3-1001',source_group:'S-1-5-21-1-2-3-513',destination_owner:'S-1-5-21-4-5-6-1002',destination_group:'S-1-5-21-4-5-6-513',trustees:['S-1-5-21-4-5-6-1002','S-1-5-18'],entries:[{kind:'allow',flags:0,mask:'0x001f01ff',trustee:'S-1-5-21-4-5-6-1002'},{kind:'allow',flags:0,mask:'0x00120089',trustee:'S-1-5-18'}],size:5,approval:'c'.repeat(64)};if(cmd==='restore_acl_file')return {path:'C:\\Users\\Fixture\\PrivateRecovery\\fixture.txt',permissions_verified:true,content_verified:true};if(cmd==='list_manifest_repair_sources')return [{generation:summary,location:'retired'}];if(cmd==='preview_manifest_repair')return {donor:'retired',target:args?.location,approval:'a'.repeat(64),generation:summary,damaged_manifest:true,missing_chunks:1,damaged_chunks:1,required_bytes:123};if(cmd==='execute_manifest_repair')return {generation:summary,repaired_chunks:2,quarantined:2};if(cmd==='preview_repository_repair')return {approval:'a'.repeat(64),missing:1,corrupt:1,unavailable:0,bytes:123};if(cmd==='execute_repository_repair')return {repaired:2,quarantined:1,verified_generations:1};if(cmd==='preview_offline_catalog')return {plan:{rows:[],order:[0],warnings:[]},packages:[{path:'C:\\Catalog\\Runtime\\runtime.msi',expected:{name:'Fixture Runtime',version:'1.0',publisher:'Fixture Publisher',sha256:'a'.repeat(64)}}],approval:'e'.repeat(64)};if(cmd==='install_offline_catalog')return {completed:true,pending:[],steps:[{index:0,result:{status:'installed_registration_verified',exit_code:0},error:null}]};if(cmd==='preview_msi_batch')return {order:[0],approval:'a'.repeat(64)};if(cmd==='execute_msi_batch')return {completed:false,pending:[0],steps:[{index:0,result:{exit_code:3010,status:'reboot_required_review_after_restart'},error:null}]};if(cmd==='profile_mapping_destinations')return [{sid:'S-1-5-21-1-2-3-1001',path:'E:\\Profiles\\Mapped'}];if(cmd==='preview_account_mapping')return {source_sid:'S-1-5-21-4-5-6-1002',source_path:'C:\\Users\\Old',destination:{sid:'S-1-5-21-1-2-3-1001',path:'E:\\Profiles\\Mapped'},approval:'e'.repeat(64)};if(cmd==='save_account_mapping')return {id:'f'.repeat(32),destination:{sid:'S-1-5-21-1-2-3-1001',path:'E:\\Profiles\\Mapped'}};if(cmd==='preview_personal_merge'&&args?.mapping==='f'.repeat(32))return {source_sid:'S-1-5-21-4-5-6-1002',source_profile:'C:\\Users\\Old',sid:'S-1-5-21-1-2-3-1001',root:'E:\\Profiles\\Mapped\\Documents',new_files:0,renamed_files:0,existing_files:0,new_dirs:0,items:[],approval:'b'.repeat(64)};if(cmd==='preview_personal_merge')return {folder:'Documents',source_sid:'S-1-5-21-4-5-6-1002',source_profile:'C:\\Users\\Source',sid:'S-1-5-21-1-2-3-1001',root:'C:\\Users\\Fixture\\Documents',approval:'a'.repeat(64),items:[{source:['Documents','fixture.txt'],destination:['fixture.txt.migrasoft-aaaaaaaa-bbbbbbbb'],action:'preserve_both'}],new_files:1,existing_files:0,renamed_files:1,new_dirs:0};if(cmd==='execute_personal_merge')return {created_files:1,created_dirs:0,existing_files:0,completed:true,error:null};if(cmd==='archive_page')return {entries:[{path:['Documents','fixture.txt'],directory:false,size:5,named_streams:0,permissions:false}],total:1,next_offset:null};if(['preview_workflow','start_workflow','inspect_workflow','step_workflow','abandon_workflow'].includes(cmd)){const preview={approval:'a'.repeat(64),destination:'C:\\WorkflowReview',items:[{generation:summary.id,folder:'generation-'+summary.id,files:1,directories:0,bytes:5,child_approval:'b'.repeat(64)}],total_bytes:5};if(cmd==='preview_workflow')return preview;const verified=cmd==='step_workflow'?1:0;return {preview,states:[verified?'verified':'pending'],verified,pending_files:0,abandoned:cmd==='abandon_workflow'};}if(cmd==='discover_personal_folders')return [{id:'Desktop',path:'C:\\FixtureDesktop',warning:null},{id:'Documents',path:'D:\\FixtureDocs',warning:null},{id:'Downloads',path:null,warning:'Unavailable'}];if(cmd==='preview_personal_backup')return {origin:{source_sid:'S-1-5-21-1-2-3-1001',source_profile:'C:\\Users\\Fixture',folders:['Desktop']},folders:[{id:'Desktop',path:'C:\\FixtureDesktop'}],approval:'a'.repeat(64)};if(cmd==='backup_personal_folders')return {generation:summary};if(cmd==='broker_lab_available')return true;if(cmd==='broker_lab_diagnostic')return {worker_pid:1234,session_id:1};if(cmd==='install_msi_interactive')return {exit_code:3010,reboot_required:true,observed_version:null,verified_installed:false,status:'reboot_required_review_after_restart'};if(cmd==='export_sqlite')return {path:'C:\\Snapshot\\snapshot.sqlite3',bytes:4096,sha256:'a'.repeat(64),quick_check_ok:true};if(cmd==='current_profile_identity')return {sid:'S-1-5-21-1-2-3-1001',token_profile:'C:\\Users\\Fixture',registry_profile:'C:\\Users\\Fixture',path_matches:true,eligible:true,elevated:false};if(cmd==='peer_addresses')return [{address:'169.254.1.2',mask:'255.255.0.0',interface_index:7}];if(cmd==='review_msi_signature')return {sha256:'a'.repeat(64),size:123,policy_accepted:false,policy_status:'0x800B0100',revocation_mode:'cached chain revocation only',note:'Not authorization to execute.'};if(cmd==='list_wsl')return [{name:'Ubuntu',version:2}];if(cmd==='export_wsl')return {path:'C:\\WslExport\\distribution.tar',size:123,sha256:'a'.repeat(64)};if(cmd==='import_wsl')return {name:'RecoveredUbuntu',directory:'C:\\WslImport',sha256:'a'.repeat(64),registered:true};if(cmd==='installer_plan')return {rows:[{source_index:0,application:{name:'Fixture MSI',version:'1.0',publisher:'Fixture',scope:'machine',view:'64-bit',registry_id:'{12345678-1234-1234-1234-123456789abc}'},action:'manual_install_candidate',requires:[],expected_sha256:null}],order:[0],warnings:[]};if(cmd==='preview_developer')return {bundle:{schema:1,artifacts:[{kind:'wsl_tar',filename:'Ubuntu.tar',size:123,sha256:'a'.repeat(64)}]},sources:['C:\\Exports\\Ubuntu.tar'],approval:'b'.repeat(64)};if(cmd==='capture_developer')return {generation:summary};if(cmd==='inspect_developer')return {schema:1,artifacts:[{kind:'wsl_tar',filename:'Ubuntu.tar',size:123,sha256:'a'.repeat(64)}]};if(cmd==='stage_developer')return summary;if(cmd==='capture_installer')return {generation:summary};if(cmd==='inspect_installer')return {application:{name:'Fixture MSI',version:'1.0'},filename:'fixture.msi',size:123,sha256:'a'.repeat(64)};if(cmd==='stage_installer')return summary;if(cmd==='capture_app_inventory'||cmd==='capture_vscode')return {generation:summary,new_chunks:1,reused_chunks:0};if(cmd==='compare_app_inventory')return {rows:[{source:{name:'Fixture Editor',version:'1',publisher:'Fixture',scope:'machine',view:'64-bit',registry_id:'fixture'},destination_versions:['2'],status:'version_differs'}],source_warnings:[],destination_warnings:[]};if(cmd==='capture_permissions')return {generation:summary};if(cmd==='preview_permissions'){const source='S-1-5-21-1-2-3-1001',destination=args?.choices?.[0]?.destination_sid??null;return {source_path:'C:\\Fixture.txt',directory:false,descriptor:{owner:source,group:'S-1-5-32-545',control:'0x8004',protected:false,entries:[{kind:'allow',flags:0,mask:'0x00120089',trustee:source}]},identities:[{source,destination,status:destination?'explicit_unverified_mapping':'unresolved'}],unresolved:destination?0:1,warnings:['Preview only. No ACL write is available.']};}if(cmd==='capture_preferences')return {generation:summary,new_chunks:1,reused_chunks:0};if(cmd==='preview_preferences')return {generation:summary.id,approval:'d'.repeat(64),changes:[{id:'theme.apps_light',label:'Light app theme',before:0,after:1}]};if(cmd==='list_preference_checkpoints')return [summary];if(cmd==='preview_preference_recovery')return {checkpoint:summary.id,approval:'a'.repeat(64),changes:[{change:{id:'theme.apps_light',label:'Apps theme',before:0,after:1},current:1,state:'can_restore'},{change:{id:'theme.system_light',label:'System theme',before:0,after:1},current:null,state:'unavailable'}]};if(cmd==='execute_preference_recovery')return {checkpoint:summary.id,status:'rolled_back',detail:'Eligible registry values returned to their original values.'};if(cmd==='apply_preferences')return {checkpoint:'e'.repeat(32),status:'applied',detail:'Registry values verified'};if(cmd==='compare_preferences')return [{id:'theme.apps_light',label:'Light app theme',source:1,destination:0,writable:true,status:'different'}];if(cmd==='inspect_metadata')return {directory:false,bytes:5,attributes:{sparse:true},creation_filetime:'123',modified_filetime:'124',accessed_filetime:'125',special_capture_required:true,native:{volume_serial:'abcdef01',file_index:'0000000000000001',links:2,streams:[{name:':extra:$DATA',size:'7',allocated:'4096'}],security_sddl:'O:SYG:SYD:(A;;FA;;;SY)',security_warning:null}};if(cmd==='inspect_backup_source')return {files:2,directories:1,entries_examined:3,logical_bytes:'10',chunk_references:2,issues:[],issue_count:0,complete:true,candidate:true,hard_link_groups:1};if(cmd==='preview_selective_restore')return {generation:summary.id,plan_id:'c'.repeat(64),files:2,directories:1,bytes:10,hard_link_groups:1};if(cmd==='execute_selective_restore')return {newly_restored:1,already_verified:0,pending_files:0};if(cmd==='list_restore_roots')return ['Documents'];if(cmd==='find_peers')return ['169.254.10.21'];if(cmd==='advertise_peer'||cmd==='stop_peer_discovery')return null;if(cmd==='prepare_peer')return 'fixture-invitation';if(cmd==='discard_peer')return null;if(cmd==='receive_peer'||cmd==='send_peer')return {bytes:123,sha256:'a'.repeat(64)};if(cmd==='preview_retention')return {active:[summary,{...summary,id:'b'.repeat(32)}],retired:[],suggested_retire:['b'.repeat(32)],plan_id:'f'.repeat(64),keep_latest:1};if(cmd==='change_retention')return {active:[summary],retired:[{...summary,id:'b'.repeat(32)}],suggested_retire:[],plan_id:'e'.repeat(64),keep_latest:1};if(cmd==='audit_repository')return {generations:1,retired_generations:0,orphan_bytes:10,referenced_objects:2,orphan_objects:1,pending_files:1,unexpected_entries:0};if(cmd==='create_repository')return {recovery_key:'b'.repeat(64)};if(cmd==='backup_folder_incremental')return {backup:{generation:summary,new_chunks:1,reused_chunks:1},journal_available:true,files_reused_without_read:args?.baseline===summary.id?1:0};if(cmd==='backup_folder')return {generation:summary,new_chunks:1,reused_chunks:1};if(cmd==='list_generations')return [summary];if(cmd==='restore_folder'||cmd==='verify_generation'||cmd==='import_archive'||cmd==='export_archive')return summary;if(cmd==='application_inventory')return {applications:[{name:'Fixture Editor',version:'1',publisher:'Fixture',scope:'current user',view:'64-bit',registry_id:'fixture'}],warnings:[]};throw Error('Unexpected mock command');}}});},{summary});await page.goto('/');});
test('backup action clears secret and shows committed result',async({page})=>{await expect(page.getByRole('button',{name:'Create backup generation'})).toBeDisabled();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Absolute source folder path').fill('C:\\FixtureData');await page.getByRole('button',{name:'Create backup generation'}).click();await expect(page.getByRole('status')).toContainText('Backup committed');await expect(page.getByLabel('Repository password',{exact:true})).toHaveValue('');});
test('restore requires explicit consent and clears it after execution',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('New destination directory (must not exist)').fill('C:\\FixtureRestored');await expect(page.getByRole('button',{name:'Restore selected generation'})).toBeDisabled();await page.getByLabel('I confirm this is a trusted destination for restored test files.').check();await page.getByRole('button',{name:'Restore selected generation'}).click();await expect(page.getByRole('status')).toContainText('Restored and verified');await expect(page.getByLabel('I confirm this is a trusted destination for restored test files.')).not.toBeChecked();});
test('inventory shows read-only mocked application results',async({page})=>{await page.getByRole('button',{name:'App inventory'}).click();await page.getByRole('button',{name:'Scan installed applications'}).click();await expect(page.getByText('Fixture Editor')).toBeVisible();});
for(const scheme of ['light','dark'] as const){test(`visual ${scheme} 1000x740`,async({page},info)=>{await page.setViewportSize({width:1000,height:740});await page.emulateMedia({colorScheme:scheme});await page.screenshot({path:info.outputPath(`${scheme}.png`),fullPage:true});if(process.env.MIGRASOFT_COMPARE_VISUAL==='1')await expect(page).toHaveScreenshot(`${scheme}.png`,{fullPage:true,animations:'disabled'});});}

test('peer invitation requires local consent and is cleared after receive',async({page})=>{await page.getByRole('button',{name:'Peer transfer'}).click();await page.getByLabel('Receiver local IPv4').fill('169.254.10.20');await page.getByLabel('Expected sender IPv4').fill('169.254.10.21');await page.getByLabel('New destination .migra file').fill('C:\\Test\\received.migra');await expect(page.getByRole('button',{name:'Prepare invitation'})).toBeDisabled();await page.getByLabel('I approve one archive',{exact:false}).check();await page.getByRole('button',{name:'Prepare invitation'}).click();await expect(page.getByLabel('Invitation code')).toHaveValue('fixture-invitation');await expect(page.getByRole('button',{name:'Back up',exact:true})).toBeDisabled();await page.getByRole('button',{name:'Start receiving'}).click();await expect(page.getByRole('status')).toContainText('123 encrypted archive bytes transferred');await expect(page.getByLabel('Invitation code')).toHaveCount(0);});
test('sender cannot send without consent',async({page})=>{await page.getByRole('button',{name:'Peer transfer'}).click();await page.getByRole('button',{name:'Send',exact:true}).click();await page.getByLabel('Private invitation from receiver').fill('fixture-code');await page.getByLabel('Sender local IPv4').fill('169.254.10.21');await page.getByLabel('Existing encrypted .migra archive').fill('C:\\Test\\source.migra');await expect(page.getByRole('button',{name:'Send archive'})).toBeDisabled();await page.getByLabel('I approve sending',{exact:false}).check();await page.getByRole('button',{name:'Send archive'}).click();await expect(page.getByRole('status')).toContainText('123 encrypted archive bytes transferred');await expect(page.getByLabel('Private invitation from receiver')).toHaveValue('');});

test('selective restore requires preview and approval and invalidates changed plans',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Dedicated recovery destination').fill('C:\\Recovered');await page.getByLabel('Recovery selection',{exact:false}).fill('Documents');await page.getByRole('button',{name:'Preview selective recovery'}).click();await expect(page.getByText('1 hard-link group will be preserved', {exact:false})).toBeVisible();await expect(page.getByRole('button',{name:'Execute approved recovery'})).toBeDisabled();await page.getByLabel('I approve this exact recovery plan',{exact:false}).check();await page.getByLabel('Recovery selection',{exact:false}).fill('Documents/other.txt');await expect(page.getByRole('button',{name:'Execute approved recovery'})).toHaveCount(0);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Preview selective recovery'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I approve this exact recovery plan',{exact:false}).check();await page.getByRole('button',{name:'Execute approved recovery'}).click();await expect(page.getByRole('status')).toContainText('Recovery verified: 1 new files');});

test('preferences capture requires consent and reports encrypted generation',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Back up Windows preferences'})).toBeDisabled();await page.getByLabel('I approve capturing the current user',{exact:false}).check();await page.getByRole('button',{name:'Back up Windows preferences'}).click();await expect(page.getByRole('status')).toContainText('Encrypted preferences generation saved');await expect(page.getByLabel('I approve capturing the current user',{exact:false})).not.toBeChecked();});
test('preferences comparison is read-only',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Compare Windows preferences'}).click();await expect(page.getByText('Light app theme')).toBeVisible();await expect(page.getByRole('status')).toContainText('No changes applied');});
test('metadata inspection warns about special attributes',async({page})=>{await page.getByRole('button',{name:'App inventory'}).click();await page.getByLabel('Absolute local entry path').fill('C:\\Fixture.txt');await page.getByRole('button',{name:'Inspect filesystem entry'}).click();await expect(page.getByText('Special capture required: Yes')).toBeVisible();await expect(page.getByText(':extra:$DATA',{exact:true})).toBeVisible();await expect(page.getByText('abcdef01',{exact:true})).toBeVisible();});

test('preference restore requires exact preview and explicit consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Compare Windows preferences'}).click();await page.getByLabel('Select Light app theme').check();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Preview preference restoration'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Apply approved preferences'})).toBeDisabled();await page.getByLabel('I approve these exact current-user registry changes',{exact:false}).check();await page.getByRole('button',{name:'Apply approved preferences'}).click();await expect(page.getByText('Preference checkpoint',{exact:true})).toBeVisible();await expect(page.getByRole('status')).toContainText('Registry values verified');});

test('broker diagnostic requires explicit consent and clears it after use',async({page})=>{await page.getByRole('button',{name:'App inventory'}).click();await expect(page.getByRole('button',{name:'Run elevated diagnostic'})).toHaveCount(0);await page.getByRole('button',{name:'Check broker lab availability'}).click();await expect(page.getByRole('button',{name:'Run elevated diagnostic'})).toBeDisabled();await page.getByLabel('I authorize the read-only UAC test in a disposable VM.').check();await page.getByRole('button',{name:'Run elevated diagnostic'}).click();await expect(page.getByText('Worker PID 1234; Windows session 1.',{exact:false})).toBeVisible();await expect(page.getByRole('button',{name:'Run elevated diagnostic'})).toBeDisabled();});

test('VS Code adapter requires explicit file selection and consent',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('VS Code User folder').fill('C:\\FixtureUser');await page.getByLabel('settings.json',{exact:true}).check();await expect(page.getByRole('button',{name:'Back up selected VS Code files'})).toBeDisabled();await page.getByLabel('I reviewed the selected files',{exact:false}).check();await page.getByLabel('keybindings.json',{exact:true}).check();await expect(page.getByRole('button',{name:'Back up selected VS Code files'})).toBeDisabled();await page.getByLabel('I reviewed the selected files',{exact:false}).check();await page.getByRole('button',{name:'Back up selected VS Code files'}).click();await expect(page.getByRole('status')).toContainText('Captured 2 files');});
test('application inventory comparison distinguishes version mismatch',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Compare application inventory'}).click();await expect(page.getByText('Different version — review')).toBeVisible();});

test('retention requires preview and consent before retiring',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Keep newest generations').fill('1');await page.getByRole('button',{name:'Preview retention'}).click();await page.getByRole('combobox',{name:'Generation action',exact:true}).selectOption('retire:'+'b'.repeat(32));await page.getByLabel('Repository password',{exact:true}).fill('fixture password');const apply=page.getByRole('button',{name:'Retire selected generation'});await expect(apply).toBeDisabled();await page.getByLabel('I approve this generation action', {exact:false}).check();await apply.click();await expect(page.getByRole('status')).toContainText('Generation retired');await expect(page.getByText('1 active · 1 retired · 0 eligible for retirement')).toBeVisible();});

test('personal folder backup requires preview and consent; selection changes clear approval',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByRole('button',{name:'Find my personal folders'}).click();await expect(page.getByLabel('Downloads',{exact:true})).toBeDisabled();await page.getByLabel('Desktop',{exact:true}).check();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Preview selected folders'}).click();await expect(page.getByRole('button',{name:'Back up selected personal folders'})).toBeDisabled();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I authorize encrypted capture',{exact:false}).check();await page.getByLabel('Documents',{exact:true}).check();await expect(page.getByRole('button',{name:'Back up selected personal folders'})).toHaveCount(0);await page.getByLabel('Documents',{exact:true}).uncheck();await page.getByRole('button',{name:'Preview selected folders'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I authorize encrypted capture',{exact:false}).check();await page.getByRole('button',{name:'Back up selected personal folders'}).click();await expect(page.getByRole('status')).toContainText('Personal folder generation');});

test('permission capture requires explicit consent',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Source entry path',{exact:true}).fill('C:\\Fixture.txt');const action=page.getByRole('button',{name:'Back up permissions snapshot'});await expect(action).toBeDisabled();await page.getByLabel('I authorize storing this entry',{exact:false}).check();await action.click();await expect(page.getByRole('status')).toContainText('Encrypted permissions snapshot saved');await expect(action).toBeDisabled();});
test('permission mapping preview has no apply action',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Inspect permissions snapshot'}).click();await expect(page.getByText('Identity translation (1 unresolved)')).toBeVisible();await page.getByLabel('Destination SID for S-1-5-21-1-2-3-1001').fill('S-1-5-21-7-8-9-1002');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Refresh mapping preview'}).click();await expect(page.getByText('Identity translation (0 unresolved)')).toBeVisible();await expect(page.getByText('Preview only. No ACL write is available.')).toBeVisible();await expect(page.getByRole('button',{name:/apply permissions/i})).toHaveCount(0);});

 test('installer capture requires independent hash and consent',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Application inventory generation ID').fill(summary.id);await page.getByRole('button',{name:'Load source applications'}).click();await page.getByRole('combobox',{name:'Source application',exact:true}).selectOption('0');await page.getByLabel('Local MSI file path').fill('C:\\Fixture.msi');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Independently trusted SHA-256',{exact:false}).fill('a'.repeat(64));const action=page.getByRole('button',{name:'Back up selected MSI'});await expect(action).toBeDisabled();await page.getByLabel('I obtained the hash independently',{exact:false}).check();await page.getByLabel('Local MSI file path').fill('C:\\Changed.msi');await expect(action).toBeDisabled();await page.getByLabel('I obtained the hash independently',{exact:false}).check();await action.click();await expect(page.getByRole('status')).toContainText('Encrypted installer bundle');});

 test('developer export preview requires fresh consent after selection changes',async({page})=>{await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Export file path 1',{exact:true}).fill('C:\\Exports\\Ubuntu.tar');await page.getByRole('button',{name:'Preview developer exports'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Back up developer exports'})).toBeDisabled();await page.getByLabel('I reviewed these completed exports',{exact:false}).check();await page.getByLabel('Export file path 1',{exact:true}).fill('C:\\Exports\\Changed.tar');await expect(page.getByRole('button',{name:'Back up developer exports'})).toHaveCount(0);await page.getByRole('button',{name:'Preview developer exports'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I reviewed these completed exports',{exact:false}).check();await page.getByRole('button',{name:'Back up developer exports'}).click();await expect(page.getByRole('status')).toContainText('Encrypted developer export generation');});

 test('archive explorer displays authenticated manifest metadata without extraction',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Browse backup entries'}).click();await expect(page.getByText('Documents/fixture.txt',{exact:true})).toBeVisible();await expect(page.getByRole('button',{name:'Next entries'})).toBeDisabled();});
 test('workflow requires consent on initialization and each next step',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Workflow destination (new or existing recovery root)').fill('C:\\WorkflowReview');await page.getByRole('combobox',{name:'Generation to add',exact:true}).selectOption(summary.id);await page.getByRole('button',{name:'Add generation to workflow'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Preview recovery workflow'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Initialize approved workflow'})).toBeDisabled();await page.getByLabel('I approve this exact workflow',{exact:false}).check();await page.getByRole('button',{name:'Initialize approved workflow'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Recover next generation'})).toBeDisabled();await page.getByLabel('I approve this exact workflow',{exact:false}).check();await page.getByRole('button',{name:'Recover next generation'}).click();await expect(page.getByText('All generation outputs verified.',{exact:true})).toBeVisible();});
 test('workflow reopening and abandonment retain the review folder',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Workflow destination (new or existing recovery root)').fill('C:\\WorkflowReview');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Open existing workflow'}).click();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await expect(page.getByRole('button',{name:'Abandon and keep files'})).toBeDisabled();await page.getByLabel('I want to abandon this workflow permanently',{exact:false}).check();await page.getByRole('button',{name:'Abandon and keep files'}).click();await expect(page.getByText('Abandoned; files retained.',{exact:true})).toBeVisible();await expect(page.getByRole('button',{name:'Recover next generation'})).toHaveCount(0);});


test('signature review does not present refusal as accepted trust',async({page})=>{await page.getByLabel('Local MSI path',{exact:true}).fill('C:\\Fixture.msi');await page.getByLabel('Expected MSI SHA-256',{exact:true}).fill('a'.repeat(64));await page.getByRole('button',{name:'Check local MSI signature'}).click();await expect(page.getByRole('status')).toContainText('did not accept');await expect(page.getByText('0x800B0100',{exact:false})).toBeVisible();});
test('WSL export requires fresh consent after path edit',async({page})=>{await page.getByRole('button',{name:'List WSL distributions'}).click();await page.getByLabel('Source WSL distribution').selectOption('Ubuntu');await page.getByLabel('New WSL export directory').fill('C:\\WslExport');const action=page.getByRole('button',{name:'Export selected WSL distribution'});await expect(action).toBeDisabled();await page.getByLabel('I authorize plaintext export',{exact:false}).check();await page.getByLabel('New WSL export directory').fill('C:\\WslExport2');await expect(action).toBeDisabled();await page.getByLabel('I authorize plaintext export',{exact:false}).check();await action.click();await expect(page.getByRole('status')).toContainText('completed and hashed');});
test('WSL import rejects option-like name and needs consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('New WSL distribution name').fill('--import');await page.getByLabel('Trusted staged WSL TAR path').fill('C:\\Review\\distribution.tar');await page.getByLabel('Expected WSL TAR SHA-256').fill('a'.repeat(64));await page.getByLabel('New WSL installation directory').fill('C:\\WslImport');await page.getByLabel('I trust the staged TAR',{exact:false}).check();const action=page.getByRole('button',{name:'Import as new WSL 2 distribution'});await expect(action).toBeDisabled();await page.getByLabel('New WSL distribution name').fill('RecoveredUbuntu');await expect(action).toBeDisabled();await page.getByLabel('I trust the staged TAR',{exact:false}).check();await action.click();await expect(page.getByRole('status')).toContainText('New WSL registration observed');});


test('interactive MSI requires renewed consent and reports unverified reboot',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Staged MSI path',{exact:true}).fill('C:\\Review\\Fixture.msi');await page.getByLabel('Expected MSI product code').fill('{12345678-1234-1234-1234-123456789abc}');await page.getByLabel('Expected MSI version').fill('1.0');await page.getByLabel('Expected MSI product name').fill('Fixture');await page.getByLabel('Expected MSI manufacturer').fill('Vendor');await page.getByLabel('Independently trusted SHA-256',{exact:true}).fill('a'.repeat(64));const action=page.getByRole('button',{name:'Install reviewed MSI'});await expect(action).toBeDisabled();await page.getByLabel('I independently trust this package',{exact:false}).check();await page.getByLabel('Expected MSI version').fill('1.1');await expect(action).toBeDisabled();await page.getByLabel('I independently trust this package',{exact:false}).check();await action.click();await expect(page.getByText('Registration verified: No',{exact:false})).toBeVisible();});
test('SQLite snapshot requires fresh plaintext consent',async({page})=>{await page.getByLabel('Source SQLite database').fill('C:\\Data\\fixture.db');await page.getByLabel('New snapshot directory').fill('C:\\Snapshot');const action=page.getByRole('button',{name:'Export SQLite snapshot'});await expect(action).toBeDisabled();await page.getByLabel('I authorize a plaintext snapshot',{exact:false}).check();await page.getByLabel('New snapshot directory').fill('C:\\Snapshot2');await expect(action).toBeDisabled();await page.getByLabel('I authorize a plaintext snapshot',{exact:false}).check();await action.click();await expect(page.getByRole('status')).toContainText('quick-checked');});
test('peer local IPv4 inventory is visible without transfer',async({page})=>{await page.getByRole('button',{name:'Peer transfer'}).click();await page.getByRole('button',{name:'List local IPv4 addresses'}).click();await expect(page.getByText('169.254.1.2',{exact:true})).toBeVisible();});

test('repair requires preview and consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Separate matching repository directory').fill('E:\\Donor');await page.getByRole('button',{name:'Preview repository repair'}).click();await expect(page.getByText('1 missing · 1 damaged',{exact:false})).toBeVisible();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');const apply=page.getByRole('button',{name:'Repair approved objects'});await expect(apply).toBeDisabled();await page.getByLabel('I authorize repair using this separate matching repository.',{exact:false}).check();await apply.click();await expect(page.getByRole('status')).toContainText('Repaired 2 objects');});
test('personal merge previews a preserve-both conflict and requires consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'Preview personal folder merge'}).click();await expect(page.getByText('fixture.txt.migrasoft-aaaaaaaa-bbbbbbbb',{exact:true})).toBeVisible();await expect(page.getByText('Archived capture account: S-1-5-21-4-5-6-1002',{exact:false})).toBeVisible();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');const apply=page.getByRole('button',{name:'Merge approved files'});await expect(apply).toBeDisabled();await page.getByLabel('I approve these exact destinations',{exact:false}).check();await apply.click();await expect(page.getByRole('status')).toContainText('Approved merge completed');});
test('MSI batch stops after reboot and requires consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Reviewed package declarations (JSON)').fill(JSON.stringify([{path:'C:\\Review\\fixture.msi',expected:{code:'{12345678-1234-1234-1234-123456789abc}',name:'Fixture',publisher:'Vendor',version:'1',sha256:'a'.repeat(64)},requires:[]}]));await page.getByRole('button',{name:'Preview verified installation order'}).click();const apply=page.getByRole('button',{name:'Install approved batch'});await expect(apply).toBeDisabled();await page.getByLabel('I independently trust all packages',{exact:false}).check();await apply.click();await expect(page.getByRole('status')).toContainText('Batch stopped');});

test('named generation repair requires exact ID, preview and explicit consent',async({page})=>{await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Separate matching repository directory').fill('E:\\Donor');const preview=page.getByRole('button',{name:'Preview generation recovery'});await page.getByLabel('Exact donor generation ID').fill('invalid');await expect(preview).toBeDisabled();await page.getByLabel('Exact donor generation ID').fill(summary.id);await preview.click();await expect(page.getByText('Damaged manifest · 1 missing',{exact:false})).toBeVisible();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');const apply=page.getByRole('button',{name:'Recover approved generation'});await expect(apply).toBeDisabled();await page.getByLabel('I approve recovering this exact generation',{exact:false}).check();await apply.click();await expect(page.getByRole('status')).toContainText('Recovered and verified');});

test('protected file restore requires preview and exact mapping consent',async({page})=>{
 await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('Exact archived file path',{exact:true}).fill('Tree\\fixture.txt');await page.getByLabel('New private destination directory').fill('C:\\Users\\Fixture\\PrivateRecovery');await page.getByRole('button',{name:'Preview recovery',exact:true}).click();await expect(page.getByText('Source owner: S-1-5-21-1-2-3-1001 → S-1-5-21-4-5-6-1002')).toBeVisible();await expect(page.getByRole('button',{name:'Recover file',exact:true})).toBeDisabled();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I approve this exact mapping and new private destination.').check();await expect(page.getByRole('button',{name:'Recover file',exact:true})).toBeEnabled();await page.getByRole('button',{name:'Recover file',exact:true}).click();await expect(page.getByRole('status')).toContainText('content and protected DACL verified');
});


test('protected tree recovery requires preview and explicit mapping consent',async({page})=>{
 await page.getByRole('button',{name:'Restore / verify'}).click();await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByRole('button',{name:'List generations'}).click();await page.getByLabel('Choose generation').selectOption(summary.id);await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('New protected tree destination').fill('C:\\Users\\Fixture\\TreeRecovery');await page.getByRole('button',{name:'Preview protected tree'}).click();await expect(page.getByText('2 files, 1 directories, 13 bytes.',{exact:false})).toBeVisible();const apply=page.getByRole('button',{name:'Recover protected tree'});await expect(apply).toBeDisabled();await page.getByLabel('Repository password',{exact:true}).fill('fixture password');await page.getByLabel('I approve this exact private tree mapping and destination.').check();await expect(apply).toBeEnabled();await page.getByLabel('New protected tree destination').fill('C:\\Users\\Fixture\\Other');await expect(apply).toHaveCount(0);
});


test('snapshot preflight remains read-only and clears stale results',async({page})=>{
 await page.getByRole('button',{name:'App inventory'}).click();
 const action=page.getByRole('button',{name:'Inspect snapshot volumes'});await expect(action).toBeDisabled();
 await page.getByLabel('Snapshot source directory').fill('C:\\Fixture');await page.getByLabel('Snapshot destination directory').fill('E:\\FixtureRepo');await action.click();
 await expect(page.getByText('Candidate volume layout',{exact:true})).toBeVisible();await expect(page.getByRole('status')).toContainText('No snapshot created');
 await page.getByLabel('Snapshot destination directory').fill('E:\\Other');await expect(page.getByText('Candidate volume layout',{exact:true})).toHaveCount(0);
});

 test('Docker recovery requires new consent after changing approved inputs',async({page})=>{
 await page.getByRole('button',{name:'Restore / verify'}).click();
 const section=page.locator('section').filter({has:page.getByRole('heading',{name:'Recover local Docker image — experimental'})});
 await section.getByLabel('Trusted installed docker.exe').fill('C:\\Tools\\docker.exe');await section.getByLabel('Trusted staged image TAR').fill('C:\\Review\\image.tar');
 await section.getByLabel('Expected full image ID').fill('sha256:'+'a'.repeat(64));await section.getByLabel('Expected archive SHA-256').fill('b'.repeat(64));await section.getByLabel('New private staging directory').fill('C:\\DockerRecovery');
 const action=section.getByRole('button',{name:'Recover reviewed Docker image'});await expect(action).toBeDisabled();await section.getByRole('checkbox').check();await expect(action).toBeEnabled();await section.getByLabel('New private staging directory').fill('C:\\DockerRecovery2');await expect(action).toBeDisabled();await section.getByRole('checkbox').check();await action.click();await expect(page.getByRole('status')).toContainText('New untagged image registration verified');
 });

test('peer discovery fills the sender address without approving a transfer',async({page})=>{
 await page.getByRole('button',{name:'Peer transfer'}).click();
 const scan=page.getByRole('button',{name:'Find nearby senders'});
 await expect(scan).toBeDisabled();
 await page.getByLabel('Receiver local IPv4').fill('169.254.10.20');
 await page.getByLabel('I approve one archive',{exact:false}).check();
 await scan.click();
 await page.getByLabel('Discovered sender IPv4').selectOption('169.254.10.21');
 await expect(page.getByLabel('Expected sender IPv4')).toHaveValue('169.254.10.21');
 await expect(page.getByLabel('I approve one archive',{exact:false})).not.toBeChecked();
 await expect(page.getByRole('button',{name:'Prepare invitation'})).toBeDisabled();
});

test('peer sender advertisement is explicitly started and stopped',async({page})=>{
 await page.getByRole('button',{name:'Peer transfer'}).click();
 await page.getByRole('button',{name:'Send',exact:true}).click();
 const advertise=page.getByRole('button',{name:'Advertise this sender'});
 await expect(advertise).toBeDisabled();
 await page.getByLabel('Sender local IPv4').fill('169.254.10.21');
 await advertise.click();
 await expect(page.getByLabel('Sender local IPv4')).toBeDisabled();
 await page.getByRole('button',{name:'Stop advertising'}).click();
 await expect(page.getByLabel('Sender local IPv4')).toBeEnabled();
 await expect(page.getByRole('status')).toContainText('Discovery stopped');
});

test('donor catalog can preview a retired recovery and changing location invalidates it', async ({page}) => {
  await page.getByRole('button', {name: 'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const secret = page.getByLabel('Repository password', {exact: true});
  await secret.fill('fixture password');
  await page.getByLabel('Separate matching repository directory').fill('E:\\Donor');
  await page.getByRole('button', {name: 'List donor generations'}).click();
  await page.getByLabel('Choose donor generation').selectOption(summary.id);
  const location = page.getByLabel('Recovered generation location');
  await location.selectOption('retired');
  await secret.fill('fixture password');
  await page.getByRole('button', {name: 'Preview generation recovery'}).click();
  await expect(page.getByText('Donor location: retired. Recovery location: retired.')).toBeVisible();
  await page.getByLabel('I approve recovering this exact generation', {exact: false}).check();
  await location.selectOption('active');
  await expect(page.getByRole('button', {name: 'Recover approved generation'})).toHaveCount(0);
});

test('preference recovery finds the checkpoint after restart and needs fresh consent', async ({page}) => {
  await page.getByRole('button', {name: 'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const secret = page.getByLabel('Repository password', {exact: true});
  await secret.fill('fixture password');
  await page.getByRole('button', {name: 'Find preference checkpoints'}).click();
  await page.getByLabel('Saved preference checkpoints').selectOption(summary.id);
  await secret.fill('fixture password');
  await page.getByRole('button', {name: 'Preview preference recovery'}).click();
  await expect(page.getByRole('row', {name: /Apps theme/})).toContainText('Eligible to recover');
  await expect(page.getByRole('row', {name: /System theme/})).toContainText('Unavailable');
  await secret.fill('fixture password');
  const recover = page.getByRole('button', {name: 'Recover approved preference values'});
  await expect(recover).toBeDisabled();
  await page.getByLabel('I approve restoring the eligible original values shown above.').check();
  await recover.click();
  await expect(page.getByRole('status')).toContainText('Eligible registry values returned');
});

test('source compatibility reports contained hard links', async ({page}) => {
  await page.getByLabel('Absolute source folder path').fill('C:\\Fixture');
  await page.getByRole('button', {name: 'Inspect source before backup'}).click();
  await expect(page.getByText('1 complete hard-link group', {exact: false})).toBeVisible();
  await expect(page.getByRole('status')).toContainText('No observed compatibility blockers');
});

test('saved account mapping is passed into the personal merge preview', async ({page}) => {
  await page.getByRole('button', {name: 'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const password = page.getByLabel('Repository password', {exact: true});
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
  await page.getByRole('button', {name: 'Find destination profiles'}).click();
  await page.getByLabel('Destination Windows profile').selectOption('S-1-5-21-1-2-3-1001');
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'Preview account mapping'}).click();
  await expect(page.getByText('Source account S-1-5-21-4-5-6-1002', {exact: false})).toBeVisible();
  await password.fill('fixture password');
  const save = page.getByRole('button', {name: 'Save approved account mapping'});
  await expect(save).toBeDisabled();
  await page.getByLabel('I approve this exact account mapping.').check();
  await save.click();
  await expect(page.getByLabel('Account mapping for merge')).toHaveValue('f'.repeat(32));
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'Preview personal folder merge'}).click();
  await expect(page.getByText('Destination: E:\\Profiles\\Mapped\\Documents', {exact: false})).toBeVisible();
});

test('NTFS incremental backup seeds and reuses its baseline', async ({page}) => {
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  await page.getByLabel('Absolute source folder path').fill('C:\\FixtureData');
  const password = page.getByLabel('Repository password', {exact: true});
  const incremental = page.getByRole('button', {name: 'Create NTFS incremental backup'});
  const baseline = page.getByLabel('Baseline generation ID');
  await password.fill('fixture password');
  await baseline.fill('invalid');
  await expect(incremental).toBeDisabled();
  await baseline.clear();
  await incremental.click();
  await expect(page.getByRole('status')).toContainText('All file contents scanned');
  await expect(baseline).toHaveValue(summary.id);
  await password.fill('fixture password');
  await incremental.click();
  await expect(page.getByRole('status')).toContainText('1 unchanged file reused');
});

test('offline MSI catalog requires review and exact install consent', async ({page}) => {
  await page.getByRole('button', {name: 'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const password = page.getByLabel('Repository password', {exact: true});
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
  const root = page.getByLabel('Local MSI catalog directory');
  const preview = page.getByRole('button', {name: 'Preview offline catalog'});
  await root.fill('C:\\Catalog');
  await page.getByLabel('Approved MSI catalog JSON').fill(JSON.stringify([
    {folder:'Runtime',file:'runtime.msi',sha256:'a'.repeat(64),requires:[]},
  ]));
  await password.fill('fixture password');
  await preview.click();
  await expect(page.getByText('Fixture Runtime 1.0 · Fixture Publisher', {exact:false})).toBeVisible();
  const install = page.getByRole('button', {name: 'Install approved catalog'});
  await password.fill('fixture password');
  await expect(install).toBeDisabled();
  await page.getByLabel('I approve installing these exact packages in the displayed order.').check();
  await root.fill('C:\\Changed');
  await expect(install).toHaveCount(0);
  await preview.click();
  await password.fill('fixture password');
  await page.getByLabel('I approve installing these exact packages in the displayed order.').check();
  await install.click();
  await expect(page.getByRole('status')).toContainText('All approved registrations verified.');
});

test('VS Code restore previews safe preferences and requires separate consent', async ({page}) => {
  await page.getByRole('button', {name: 'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const password = page.getByLabel('Repository password', {exact: true});
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
  await password.fill('fixture password');
  await page.getByRole('button', {name: 'Preview VS Code restore'}).click();
  await expect(page.getByText('editor.tabSize = 2')).toBeVisible();
  await password.fill('fixture password');
  const apply = page.getByRole('button', {name: 'Restore approved VS Code preferences'});
  await expect(apply).toBeDisabled();
  await page.getByLabel('I approve creating this VS Code configuration file with the listed preferences.').check();
  await apply.click();
  await expect(page.getByRole('status')).toContainText('The configuration file was created and verified.');
});

test('NTFS journal broker requires scoped approval and preserves large identifiers', async ({page}) => {
  await page.getByRole('button', {name: 'App inventory'}).click();
  const drive = page.getByLabel('NTFS drive letter');
  await drive.fill('C');
  const preview = page.getByRole('button', {name: 'Preview journal volume'});
  await preview.click();
  await expect(page.getByText('Serial 1234ABCD', {exact:false})).toBeVisible();
  const query = page.getByRole('button', {name: 'Read approved journal status'});
  await expect(query).toBeDisabled();
  await page.getByLabel('I approve reading journal status on this volume.').check();
  await drive.fill('D');
  await expect(query).toHaveCount(0);
  await drive.fill('C');
  await preview.click();
  await page.getByLabel('I approve reading journal status on this volume.').check();
  await query.click();
  await expect(page.getByText('18446744073709551614', {exact:true})).toBeVisible();
  await expect(query).toBeDisabled();
});

test('VSS folder backup invalidates stale consent and reports the published generation', async ({page}) => {
  const secret = page.getByLabel('Repository password', {exact:true});
  const source = page.getByLabel('Absolute source folder path');
  const preview = page.getByRole('button', {name:'Preview VSS backup'});
  const start = page.getByRole('button', {name:'Start approved VSS backup'});
  const confirm = page.getByLabel('I approve a VSS backup', {exact:false});
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  await source.fill('C:\\FixtureData');
  await secret.fill('fixture password');
  await preview.click();
  await expect(page.getByText('Source NTFS', {exact:true})).toBeVisible();
  await expect(secret).toBeEmpty();
  await confirm.check();
  await expect(start).toBeDisabled();
  await source.fill('C:\\ChangedData');
  await expect(start).toHaveCount(0);
  await secret.fill('fixture password');
  await preview.click();
  await secret.fill('fixture password');
  await expect(start).toBeDisabled();
  await confirm.check();
  await start.click();
  await expect(page.getByRole('status')).toContainText('VSS folder backup saved. Generation '+summary.id);
  await expect(start).toHaveCount(0);
});

test('VSS source-set and component changes invalidate approval', async ({page}) => {
  const secret = page.getByLabel('Repository password', {exact:true});
  const additional = page.getByLabel('Additional VSS source folders', {exact:false});
  const componentMode = page.getByLabel('Include eligible VSS writer components', {exact:false});
  const preview = page.getByRole('button', {name:'Preview VSS backup'});
  const start = page.getByRole('button', {name:'Start approved VSS backup'});
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  await page.getByLabel('Absolute source folder path').fill('C:\\FixtureData');
  await additional.fill('D:\\DatabaseLogs');
  await secret.fill('fixture password');
  await preview.click();
  await expect(page.getByText('Additional NTFS', {exact:true})).toBeVisible();
  await page.getByLabel('I approve a VSS backup', {exact:false}).check();
  await componentMode.check();
  await expect(start).toHaveCount(0);
  await secret.fill('fixture password');
  await preview.click();
  await expect(page.getByText('Windows will ask you to approve the eligible writer components it finds.')).toBeVisible();
  await secret.fill('fixture password');
  await expect(start).toBeDisabled();
  await page.getByLabel('I approve a VSS backup', {exact:false}).check();
  await start.click();
  await expect(page.getByRole('status')).toContainText('VSS folder backup saved');
});

test('settings coverage shows applicability and can include archived values', async ({page}) => {
  await page.getByRole('button',{name:'Inspect settings on this PC'}).click();
  await expect(page.getByRole('cell',{name:/One page/})).toBeVisible();
  await expect(page.getByText('Required device unavailable',{exact:true})).toBeVisible();
  await page.getByLabel('Migration option').selectOption('other_workflow');
  await expect(page.getByRole('rowheader',{name:/Wi-Fi profiles/})).toBeVisible();
  await expect(page.getByRole('rowheader',{name:/Vertical wheel lines/})).toHaveCount(0);
  await page.getByRole('button',{name:'Restore / verify'}).click();
  await page.getByLabel('Absolute repository folder path').fill('E:\\FixtureRepo');
  const secret=page.getByLabel('Repository password',{exact:true});
  await secret.fill('fixture password');
  await page.getByRole('button',{name:'List generations'}).click();
  await page.getByLabel('Choose generation').selectOption(summary.id);
  await secret.fill('fixture password');
  await page.getByRole('button',{name:'Review settings coverage with selected backup'}).click();
  await page.getByLabel('Find a Windows setting').fill('wheel lines');
  await expect(page.getByText('Windows build 26100 · Archive settings schema 3')).toBeVisible();
  await expect(page.getByRole('cell',{name:'3',exact:true})).toBeVisible();
});
