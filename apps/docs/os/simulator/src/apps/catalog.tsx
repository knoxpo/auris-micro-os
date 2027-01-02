import type { Injector, Provider } from '@joinbud/di';
import type { ComponentType } from 'react';
import type { MenuItem } from '../prism/components.tsx';
import { editorMenus, editorProviders, EditorView } from './editor/Editor.tsx';
import { filesMenus, FilesState, FilesView } from './files/Files.tsx';
import { settingsMenus, SettingsState, SettingsView } from './settings/Settings.tsx';
import { soon } from './Soon.tsx';

export type AppId = 'files' | 'editor' | 'terminal' | 'monitor' | 'settings';
/** A menu in the menu bar. Items are read when it opens. */
export interface AppMenu { label: string; items: (app: Injector) => MenuItem[] }
interface AppDefinition { name: string; /** Other words people look for it by. */ words: string; providers: readonly Provider[]; View: ComponentType; menus?: AppMenu[] }

export const catalog: Record<AppId, AppDefinition> = {
  files: { name: 'Files', words: 'folders documents downloads pictures browse', providers: [FilesState], View: FilesView, menus: filesMenus },
  editor: { name: 'Editor', words: 'write text note code', providers: editorProviders, View: EditorView, menus: editorMenus },
  terminal: { name: 'Terminal', words: 'shell command line console', providers: [], View: soon('terminal', 'Terminal', 'A safe simulated shell over the same files.') },
  monitor: { name: 'Monitor', words: 'resource activity running processes memory', providers: [], View: soon('monitor', 'Resource Monitor', 'See what is running, and stop it.') },
  settings: { name: 'Settings', words: 'preferences appearance dock accessibility about', providers: [SettingsState], View: SettingsView, menus: settingsMenus },
};
