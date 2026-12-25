import { defineConfig } from 'vite';

export default defineConfig({
  clearScreen: false,
  server: { port: 5178, strictPort: true },
  build: { target: 'safari17', emptyOutDir: true },
});
