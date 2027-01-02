import { signal } from '@joinbud/delta';
import { service } from '@joinbud/di';

/** What the Editor saved. It outlives a restart. For now: one note in memory, until there is storage. */
export const SavedNote = service(() => ({ text: signal('') }), { name: 'SavedNote', providedIn: 'root' });
