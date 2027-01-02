import { service } from '@joinbud/di';
import type { Arrangement } from '../core/files.ts';
import { own } from './people.ts';

/** How folders are shown, for each person. It outlives closing Files and a restart. For now: in memory until there is storage, and the same for every folder. */
export const FileView = service(
  () => ({ view: own<'list' | 'grid'>(() => 'grid'), info: own(() => true), arrangement: own<Arrangement>(() => ({ sort: 'name', reverse: false, group: 'none' })) }),
  { name: 'FileView', providedIn: 'root' },
);
