import {defineConfig,devices} from '@playwright/test';
export default defineConfig({testDir:'./tests',use:{baseURL:'http://127.0.0.1:1420',...devices['Desktop Chrome']},webServer:{command:'npm run dev -- --host 127.0.0.1 --port 1420 --strictPort',url:'http://127.0.0.1:1420',reuseExistingServer:!process.env.CI},reporter:[['list'],['html',{open:'never'}]]});
