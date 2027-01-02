import { signal } from '@joinbud/delta';
import { inject, type Injector, onDispose, type Provider, service, token } from '@joinbud/di';
import { BootInjector } from './host.ts';

export const InstanceId = token<string>('InstanceId');

/** An app that can hold unsaved work provides this. `save` rejects when it did not work. */
export interface Unsaved { dirty: () => boolean; save: () => Promise<void> }
export const Unsaved = token<Unsaved>('Unsaved');

/** Owns app instances. Their state lives in these injectors, so no view or mode change can lose it. */
export const Runtime = service(
  () => {
    const boot = inject(BootInjector);
    const instances = new Map<string, Injector>();
    const ids = signal<readonly string[]>([]);
    let next = 0;
    onDispose(() => instances.clear());

    return {
      ids: ids.asReadonly(),
      injector: (id: string) => instances.get(id),
      /** The unsaved work of an app, if it has any right now. */
      unsaved(id: string): Unsaved | undefined {
        const work = instances.get(id)?.get(Unsaved, { optional: true });
        return work?.dirty() ? work : undefined;
      },
      launch(appId: string, providers: readonly Provider[]): string {
        const id = `${appId}#${++next}`;
        const app = boot.createChild({
          providers: [{ provide: InstanceId, useValue: id }, ...providers] as readonly Provider[],
        });
        app.activate();
        instances.set(id, app);
        ids.update((all) => [...all, id]);
        return id;
      },
      /** The caller has already unmounted the view and settled any unsaved work. */
      terminate(id: string) {
        const app = instances.get(id);
        instances.delete(id);
        ids.update((all) => all.filter((other) => other !== id));
        app?.dispose();
      },
    };
  },
  { name: 'Runtime' },
);
