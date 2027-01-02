import { createContext, use } from 'react';

/** Apps lay out from their own window width, not from the device. */
export type WindowWidth = 'narrow' | 'medium' | 'wide';
export const WindowWidthContext = createContext<WindowWidth>('wide');
export const useWindowWidth = () => use(WindowWidthContext);
