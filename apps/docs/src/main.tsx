import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { RouterProvider } from 'react-router';
import { Snippets } from '@/components/code';
import { Versions } from '@/components/site/versions';
import { base } from '@/lib/base';
import type { Data } from '@/lib/model';
import { createRouter } from './router';
import './styles/index.css';

const container = document.getElementById('root');
if (!container) throw new Error('Missing root element');
const root = createRoot(container);
// The home page opens with the processor, so that loads together with the text.
if (location.pathname === base) import('@/components/processor/processor').catch(() => {});
try {
  const response = await fetch(`${base}reference.json`);
  if (!response.ok) throw new Error(`Could not load the documentation (HTTP ${response.status})`);
  const data: Data = await response.json();
  root.render(
    <StrictMode>
      <Snippets value={data.snippets}>
        <Versions value={data.versions}>
          <RouterProvider router={createRouter(data)} />
        </Versions>
      </Snippets>
    </StrictMode>,
  );
} catch (error) {
  root.render(<main role="alert">{String(error)}</main>);
}

// Keeps the site for the times without a network, and makes it an app that can be installed.
if (import.meta.env.PROD && 'serviceWorker' in navigator)
  navigator.serviceWorker.register(`${base}sw.js`).catch(() => {});
