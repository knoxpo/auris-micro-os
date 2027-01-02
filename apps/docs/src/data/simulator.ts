import { base } from '@/lib/base';

/** The desktop of Auris OS as a web app. It is a page of its own in this project, in `os/simulator/`, and is built with the site. */
export const simulator = `${base}os/simulator/`;

export type Device = 'desktop' | 'tablet' | 'phone';

/** The screens that the preview can be on. The simulator chooses its layout by the size, and has the tours by these names. */
export const devices: Record<Device, { name: string; width: number; height: number; tours: Array<[id: string, name: string]> }> = {
  desktop: {
    name: 'Desktop',
    width: 1280,
    height: 800,
    tours: [
      ['unlock', 'Unlock it'],
      ['windows', 'Arrange windows'],
      ['files', 'Look into files'],
      ['write', 'Write a note'],
      ['spaces', 'Use workspaces'],
      ['look', 'Change the look'],
    ],
  },
  tablet: {
    name: 'Tablet',
    width: 768,
    height: 1024,
    tours: [
      ['unlock', 'Unlock it'],
      ['apps', 'Move between apps'],
      ['files', 'Look into files'],
      ['write', 'Write a note'],
      ['spaces', 'Use workspaces'],
      ['look', 'Change the look'],
    ],
  },
  phone: {
    name: 'Phone',
    width: 390,
    height: 844,
    tours: [
      ['unlock', 'Unlock it'],
      ['apps', 'Move between apps'],
      ['files', 'Look into files'],
      ['write', 'Write a note'],
      ['look', 'Change the look'],
    ],
  },
};

/** The device that somebody is on. Made for fingers and narrow is a phone, made for fingers is a tablet, and the rest is a computer. */
export const deviceFor = (fingers: boolean, shortSide: number): Device => (fingers ? (shortSide < 600 ? 'phone' : 'tablet') : 'desktop');

/** A computer with a narrow window is still a computer, so this asks the screen and not the window. */
export const visitorDevice = (): Device => deviceFor(matchMedia('(pointer: coarse)').matches, Math.min(screen.width, screen.height));
