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
 * Nano and Lite, settings, signed updates by cable, recovery and the supervisor. They passed on the
 * ESP32 on 27 and 28 December 2026, but `main` does not have them. Make this 'Works' when it does.
 */
export const phase4: Status = 'Tested' as Status;
