import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { join } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

/** Render the pages again and reload the browser when a page, `meta.json`, the change log or the roadmap changes. */
function liveContent(): Plugin {
  return {
    name: 'auris-live-content',
    configureServer(server) {
      const content = join(import.meta.dirname, 'content');
      const changelog = join(import.meta.dirname, '../../CHANGELOG.md');
      const roadmap = join(import.meta.dirname, '../../docs/roadmap.md');
      server.watcher.add([content, changelog, roadmap]);
      server.watcher.on('all', (_, path) => {
        if (!path.startsWith(content) && path !== changelog && path !== roadmap) return;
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
  // `@/` is `src/`, as in tsconfig.json.
  resolve: { alias: { '@': join(import.meta.dirname, 'src') } },
  build: { target: 'esnext' },
  // The logo and icons live in the brand folder of the repository.
  server: { fs: { allow: ['../..'] } },
});
