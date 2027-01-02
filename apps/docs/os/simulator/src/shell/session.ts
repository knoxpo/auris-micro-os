import { signal } from '@joinbud/delta';
import { inject, service } from '@joinbud/di';
import type { AppId } from '../apps/catalog.tsx';
import { next } from '../core/session.ts';
import { Power } from '../platform/host.ts';
import { Notices } from '../platform/notices.ts';
import { People, type PersonId } from '../platform/people.ts';
import { Widgets } from '../platform/widgets.ts';
import { Desk } from './desk.ts';

export type Ending = 'logout' | 'restart' | 'shutdown';
/** Asked when something would close apps that hold unsaved work. */
export interface Question { then: Ending | 'close'; /** Everything that would close. */ ids: readonly AppId[]; unsaved: readonly AppId[]; /** Who logs in next, if not the same person. */ to?: PersonId | undefined; saving?: boolean; failed?: boolean }

/**
 * The only way to close apps or end a session, so unsaved work is never lost without an answer.
 * Cancel, and a save that fails, leave everything as it was.
 */
export const Session = service(
  () => {
    const power = inject(Power);
    const desk = inject(Desk);
    const notices = inject(Notices);
    const people = inject(People);
    const widgets = inject(Widgets);
    const question = signal<Question | null>(null);
    const dirty = (ids: readonly AppId[]) => ids.filter((id) => desk.unsaved(id));

    const finish = ({ then, ids, to }: Question) => {
      question.set(null);
      if (then === 'close') { ids.forEach(desk.drop); return; }
      if (then === 'logout') {
        ids.forEach(desk.drop);
        notices.clear();
        desk.goHome();
        if (to) people.choose(to);
      }
      power.send(then); // restart and shutdown dispose the whole boot, this service included
    };
    const ask = (then: Question['then'], ids: readonly AppId[], to?: PersonId) => {
      if (question.peek()) return;
      const q: Question = { then, ids, to, unsaved: dirty(ids) };
      if (q.unsaved.length) question.set(q); else finish(q);
    };
    const rest = (command: 'lock' | 'sleep') => { desk.show(null); widgets.edit(false); power.send(command); };

    return {
      question: question.asReadonly(),
      close: (...ids: AppId[]) => ask('close', ids),
      end(then: Ending, to?: PersonId) { if (next(power.state.peek(), then)) ask(then, desk.order.peek(), to); },
      lock: () => rest('lock'),
      sleep: () => rest('sleep'),
      cancel() { if (!question.peek()?.saving) question.set(null); },
      discard() { const q = question.peek(); if (q && !q.saving) finish(q); },
      async save() {
        const q = question.peek();
        if (!q || q.saving) return;
        question.set({ ...q, saving: true, failed: false });
        // An app that throws instead of rejecting counts as failed too.
        const results = await Promise.allSettled(q.unsaved.map(async (id) => desk.unsaved(id)?.save()));
        const left = dirty(q.ids);
        if (left.length || results.some((r) => r.status === 'rejected')) question.set({ ...q, unsaved: left.length ? left : q.unsaved, saving: false, failed: true });
        else finish(q);
      },
    };
  },
  { name: 'Session' },
);
