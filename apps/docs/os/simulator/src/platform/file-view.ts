import { signal } from '@joinbud/delta';
import { service } from '@joinbud/di';
import type { Arrangement } from '../core/files.ts';

/** How folders are shown. It outlives closing Files and a restart. For now: in memory until there is storage, and the same for every folder. */
export const FileView = service(
  () => ({ view: signal<'list' | 'grid'>('grid'), info: signal(true), arrangement: signal<Arrangement>({ sort: 'name', reverse: false, group: 'none' }) }),
  { name: 'FileView', providedIn: 'root' },
);
