import { computed, signal } from '@joinbud/delta';
import { useDeltaValue } from '@joinbud/delta-react';
import { inject, service } from '@joinbud/di';
import { useInject } from '@joinbud/react';
import { useRef } from 'react';
import type { AppMenu } from '../catalog.tsx';
import { SavedNote } from '../../platform/note.ts';
import { Unsaved } from '../../platform/runtime.ts';
import { Button, Glass } from '../../prism/components.tsx';

/** For now: one note, enough to have unsaved work. It can edit files once they are stored. */
export const EditorState = service(
  () => {
    const { text: saved, save } = inject(SavedNote);
    const text = signal(saved.peek());
    const dirty = computed(() => text() !== saved());
    return { text, dirty, save: async () => save(text.peek()) };
  },
  { name: 'EditorState' },
);
export const editorProviders = [EditorState, { provide: Unsaved, useFactory: () => { const { dirty, save } = inject(EditorState); return { dirty: () => dirty.peek(), save }; } }];
export const editorMenus: AppMenu[] = [{ label: 'File', items: (app) => { const { dirty, save } = app.get(EditorState); return [{ label: 'Save', disabled: !dirty.peek(), run: save }]; } }];

export function EditorView() {
  const { text, dirty, save } = useInject(EditorState);
  const [value, edited] = [useDeltaValue(text), useDeltaValue(dirty)];
  const note = useRef<HTMLTextAreaElement>(null);
  return (
    <div className="files-main editor">
      <div className="toolbar">
        <Glass className="editor-title"><strong>Note</strong><span role="status">{edited ? 'Edited' : value ? 'Saved' : ''}</span></Glass>
        <Glass><Button disabled={!edited} onClick={() => { void save(); note.current!.focus(); }}>Save</Button></Glass>
      </div>
      <textarea
        ref={note} data-autofocus
        className="scroller" aria-label="Note" value={value} spellCheck={false} placeholder="Write something. Saving keeps it until you reload this page."
        onChange={(e) => text.set(e.target.value)}
        onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 's') { e.preventDefault(); void save(); } }}
      />
    </div>
  );
}
