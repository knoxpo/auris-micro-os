import { service } from '@joinbud/di';
import { own } from './people.ts';

/** What the Editor saved. It outlives a restart. For now: one note in memory, until there is storage. */
export const SavedNote = service(() => { const note = own(() => ''); return { text: note.value, save: note.set }; }, { name: 'SavedNote', providedIn: 'root' });
