import { buttonVariants } from 'fumadocs-ui/components/ui/button';
import { Pause, Play } from 'lucide-react';
import { type CSSProperties, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Link } from 'react-router';
import type { BlockId, Scene } from './processor';
import { type Profile, profiles } from './profiles';

interface Step {
  title: string;
  text: string;
  url: string;
  blocks: BlockId[];
  flows: Array<[BlockId, BlockId]>;
}

/** What the processor does from power-on, in the order of docs/how-it-works. */
const steps: Step[] = [
  {
    title: 'Power on',
    text: "The chip's ROM loads the Auris bootloader from flash.",
    url: '/docs/how-it-works',
    blocks: ['rom', 'boot'],
    flows: [['boot', 'rom']],
  },
  {
    title: 'Check',
    text: 'The bootloader checks the SHA-256 of the whole program before it starts it.',
    url: '/docs/ota/slots',
    blocks: ['core0', 'slotA', 'ram'],
    flows: [
      ['slotA', 'core0'],
      ['slotA', 'ram'],
    ],
  },
  {
    title: 'Run',
    text: 'The kernel starts all threads. The most urgent one runs first.',
    url: '/docs/kernel/threads',
    blocks: ['core0', 'ram'],
    flows: [
      ['ram', 'core0'],
      ['core0', 'ram'],
    ],
  },
  {
    title: 'Wait',
    text: 'Nothing to do. The processor waits, with one alarm set and no periodic tick.',
    url: '/docs/kernel/time',
    blocks: ['timer'],
    flows: [],
  },
  {
    title: 'React',
    text: 'An interrupt wakes a waiting thread within 5.2 µs, in 99 of 100 measurements on an idle system.',
    url: '/docs/kernel/interrupts',
    blocks: ['serial', 'interrupts', 'core0'],
    flows: [
      ['serial', 'interrupts'],
      ['interrupts', 'core0'],
    ],
  },
  {
    title: 'Recover',
    text: 'After a panic, a record survives the reset, and the next start keeps it in flash.',
    url: '/docs/kernel/crash-records',
    blocks: ['rtc', 'records'],
    flows: [['rtc', 'records']],
  },
];

const names: Partial<Record<BlockId, string>> = {
  core0: 'Core 0',
  ram: 'RAM',
  rom: 'ROM',
  timer: 'Timer',
  interrupts: 'Interrupts',
  serial: 'Serial',
  rtc: 'RTC memory',
  boot: 'Bootloader',
  slotA: 'Slot A',
  records: 'Crash records',
};

const watchTheme = (changed: () => void) => {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributeFilter: ['class'] });
  return () => observer.disconnect();
};
const useDark = () =>
  useSyncExternalStore(watchTheme, () => document.documentElement.classList.contains('dark'));

const SECONDS = 5;

export function Hero() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const gap = useRef<HTMLDivElement>(null);
  const labels = useRef(new Map<BlockId, HTMLElement>());
  const [scene, setScene] = useState<Scene | null>(null);
  const [failed, setFailed] = useState(false);
  const [still] = useState(() => matchMedia('(prefers-reduced-motion: reduce)').matches);
  const [playing, setPlaying] = useState(!still);
  const [index, setIndex] = useState(0);
  const [profile, setProfile] = useState<Profile>(profiles[2]);
  const dark = useDark();
  const step = steps[index];

  useEffect(() => {
    let gone = false;
    let made: Scene | undefined;
    // Its own chunk, so the text of the page does not wait for it.
    import('./processor')
      .then(({ createProcessor }) => {
        if (gone || !canvas.current || !gap.current) return;
        made = createProcessor(canvas.current, gap.current, labels.current, still);
        setScene(made);
      })
      .catch(() => setFailed(true));
    return () => {
      gone = true;
      made?.dispose();
    };
  }, [still]);
  useEffect(() => scene?.colour(profile.mark, dark), [scene, profile, dark]);
  useEffect(() => scene?.show(step.blocks, step.flows), [scene, step]);
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(() => setIndex((index + 1) % steps.length), SECONDS * 1000);
    return () => clearTimeout(timer);
  }, [playing, index]);

  return (
    <section className="au-hero" style={{ '--au-accent': profile.mark } as CSSProperties}>
      <div className="au-stage-3d" data-ready={scene ? true : undefined} data-failed={failed || undefined}>
        <canvas
          ref={canvas}
          role="img"
          aria-label="A processor on its board, with two cores, memory, timers and flash. The parts that are at work light up. It is a picture of how they work together, not of the real layout."
        />
        <div aria-hidden="true">
          {(Object.keys(names) as BlockId[]).map((id) => (
            <span
              key={id}
              ref={(element) => {
                if (element) labels.current.set(id, element);
              }}
              className="au-label"
              data-on={(scene && step.blocks.includes(id)) || undefined}
            >
              {names[id]}
            </span>
          ))}
        </div>
      </div>

      <div className="au-hero-text">
        <p className="au-eyebrow">Auris Micro OS</p>
        <h1>
          Build closer
          <br />
          to hardware.
        </h1>
        <p className="mt-5 max-w-md text-lg text-fd-muted-foreground">
          A Rust-first operating system for constrained microcontrollers, with a kernel and a
          bootloader of its own.
        </p>
        <div className="mt-7 flex flex-wrap gap-3">
          <Link to="/docs/quick-start" className={`${buttonVariants({ color: 'primary' })} au-cta`}>
            Get started
          </Link>
          <a href="#profiles" className={`${buttonVariants({ color: 'outline' })} au-cta`}>
            Explore profiles
          </a>
        </div>
        <p className="au-eyebrow mt-6">First target / ESP32-WROOM-32</p>
      </div>

      <div ref={gap} className="au-gap" />

      <div className="au-steps-panel">
        <div className="flex items-start gap-3">
          <button
            type="button"
            className="au-play"
            onClick={() => setPlaying(!playing)}
            aria-label={playing ? 'Pause the steps' : 'Play the steps'}
          >
            {playing ? <Pause /> : <Play />}
          </button>
          <p className="min-h-[4.5rem] text-sm sm:min-h-12" aria-live={playing ? 'off' : 'polite'}>
            <strong className="font-semibold">{step.title}.</strong> {step.text}{' '}
            <Link to={step.url} className="whitespace-nowrap underline underline-offset-2">
              Read more
            </Link>
          </p>
        </div>
        <ol className="au-step-row">
          {steps.map((entry, i) => (
            <li key={entry.title}>
              <button
                type="button"
                aria-current={i === index ? 'step' : undefined}
                onClick={() => {
                  setPlaying(false);
                  setIndex(i);
                }}
              >
                <span
                  key={`${i === index}`}
                  className="au-progress"
                  data-playing={(playing && i === index) || undefined}
                />
                {entry.title}
              </button>
            </li>
          ))}
        </ol>
      </div>

      <div className="au-profile-row" role="group" aria-label="Profiles">
        {profiles.map((entry) => (
          <button
            key={entry.id}
            type="button"
            aria-pressed={entry === profile}
            onClick={() => setProfile(entry)}
          >
            <img src={entry.icon} alt="" width="30" height="32" />
            <span>
              <span className="block text-sm font-semibold">{entry.short}</span>
              <span className="block font-mono text-xs text-fd-muted-foreground">
                {entry.flash}
              </span>
            </span>
          </button>
        ))}
      </div>
      <p className="au-profile-note" role="status">
        {profile.works
          ? 'Auris Micro is the first target: a planned budget of 2 MiB for the whole flash.'
          : `${profile.name} is on the roadmap. Nothing runs on it yet, and the picture shows the first target.`}
      </p>
    </section>
  );
}
