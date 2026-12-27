import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { join } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

/** Render the pages again and reload the browser when a Markdown page or `meta.json` changes. */
function liveContent(): Plugin {
  return {
    name: 'auris-live-content',
    configureServer(server) {
      const content = join(import.meta.dirname, 'content');
      server.watcher.add(content);
      server.watcher.on('all', (_, path) => {
        if (!path.startsWith(content)) return;
        const result = Bun.spawnSync([process.execPath, 'scripts/generate.ts'], {
          cwd: import.meta.dirname,
          stderr: 'inherit',
        });
        if (result.exitCode === 0) server.ws.send({ type: 'full-reload' });
      });
    },
  };
}

export default defineConfig({
  // DOCS_BASE is the path of a site that is not at the root of its host, such as `/docs-site/`.
  base: process.env.DOCS_BASE ?? '/',
  plugins: [react(), tailwindcss(), liveContent()],
  publicDir: '.source',
  build: { target: 'esnext' },
  // The logo and icons live in the brand folder of the repository.
  server: { fs: { allow: ['../..'] } },
});
