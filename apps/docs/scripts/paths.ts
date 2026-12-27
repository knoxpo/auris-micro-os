import { resolve } from 'node:path';

export const docsDir = resolve(import.meta.dir, '..');
export const root = resolve(docsDir, '../..');
export const repository = 'https://github.com/knoxpo/auris-micro-os';
