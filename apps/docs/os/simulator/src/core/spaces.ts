export interface Space { id: number; name: string }
/** The rules for workspaces. */
export const MAX_SPACES = 8;
export const MAX_NAME = 24;

/** One more, with the lowest free number in its name. The same list when it is full. */
export function add(all: readonly Space[]): readonly Space[] {
  if (all.length >= MAX_SPACES) return all;
  let n = 1;
  while (all.some((s) => s.name === `Workspace ${n}`)) n++;
  return [...all, { id: Math.max(0, ...all.map((s) => s.id)) + 1, name: `Workspace ${n}` }];
}
/** Why a name cannot be used, or undefined. */
export function nameProblem(all: readonly Space[], id: number, name: string): string | undefined {
  const clean = name.trim();
  if (!clean) return 'Enter a name.';
  if (clean.length > MAX_NAME) return `Use ${MAX_NAME} characters or fewer.`;
  if (all.some((s) => s.id !== id && s.name.toLowerCase() === clean.toLowerCase())) return 'Another workspace has this name.';
}
/** Moves one place left or right, or stays at the end. */
export function shift(all: readonly Space[], id: number, by: -1 | 1): readonly Space[] {
  const from = all.findIndex((s) => s.id === id);
  const to = from + by;
  if (from < 0 || to < 0 || to >= all.length) return all;
  const next = [...all];
  [next[from], next[to]] = [next[to]!, next[from]!];
  return next;
}
/** The neighbour that takes over when a workspace goes away. */
export const neighbour = (all: readonly Space[], id: number): Space | undefined => {
  const at = all.findIndex((s) => s.id === id);
  return all[at - 1] ?? all[at + 1];
};
