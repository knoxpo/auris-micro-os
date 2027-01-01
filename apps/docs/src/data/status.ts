/*
 * How far a thing is, for every page that shows a status. When work moves on, change it here:
 * Planned, then Tested, then Works. docs/roadmap.md decides, and names the test that shows it.
 */
export type Status = 'Works' | 'Tested' | 'Planned';

export const statusText: Record<Status, string> = {
  Works: 'Works today',
  Tested: 'Tested on the board, comes next',
  Planned: 'Planned',
};

/**
 * Settings that last. The store passed on the ESP32 in every profile, but the `auris` package does
 * not offer it to programs yet. Make this 'Works' when it does.
 */
export const settings: Status = 'Tested';
