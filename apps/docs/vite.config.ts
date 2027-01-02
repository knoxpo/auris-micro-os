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

/** What makes the simulation of Auris OS an app that can be installed. Its own source does not know this site. */
function simulatorApp(): Plugin {
  let base = '/';
  let build = false;
  return {
    name: 'auris-simulator-app',
    configResolved(config) {
      base = config.base;
      build = config.command === 'build';
    },
    transformIndexHtml(html, { path }) {
      if (!path.includes('os/simulator')) return html;
      return [
        { tag: 'link', attrs: { rel: 'manifest', href: `${base}os.webmanifest` } },
        { tag: 'link', attrs: { rel: 'apple-touch-icon', href: `${base}icons/os-180.png` } },
        ...(build ? [{ tag: 'script', children: `navigator.serviceWorker?.register(${JSON.stringify(`${base}sw.js`)}).catch(() => {})` }] : []),
      ];
    },
  };
}

export default defineConfig({
  // DOCS_BASE is the path of a site that is not at the root of its host, such as `/docs-site/`.
  base: process.env.DOCS_BASE ?? '/',
  plugins: [react(), tailwindcss(), liveContent(), simulatorApp()],
  publicDir: '.source',
  // `@/` is `src/`, as in tsconfig.json.
  resolve: { alias: { '@': join(import.meta.dirname, 'src') } },
  // The simulation of Auris OS is a page of its own, which the site shows in a frame.
  build: {
    target: 'esnext',
    rolldownOptions: { input: ['index.html', 'os/simulator/index.html'].map((page) => join(import.meta.dirname, page)) },
  },
  // The logo and icons live in the brand folder of the repository.
  server: { fs: { allow: ['../..'] } },
});
