import { defineConfig } from 'vite';

export default defineConfig({
  server: {
    // The Rust build folder holds many thousands of files that the interface
    // never uses. Watching it made the development server slow to start.
    watch: { ignored: ['**/src-tauri/**'] },
  },
});
