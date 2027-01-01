import { useState } from 'react';
import { Link } from 'react-router';
import { Snippet } from '@/components/code';
import PriorityInheritance from '@/demos/priority-inheritance';
import { Points, ProductPage, Section, Today } from '@/components/product';
import type { SnippetName } from '@/data/snippets';

interface Primitive {
  name: string;
  /** What a reader wants to do. */
  need: string;
  snippet: SnippetName;
  points: Array<[title: string, text: string]>;
  url: string;
}

const primitives: Primitive[] = [
  {
    name: 'Semaphore',
    need: 'Say that something happened, or count it',
    snippet: 'semaphore',
    points: [
      ['Straight to the one that waits.', 'Nobody else can take the permit in between.'],
      ['Also from an interrupt.', 'A handler has its own call for it, which never waits.'],
    ],
    url: '/docs/kernel/primitives#semaphore',
  },
  {
    name: 'Mutex',
    need: 'Protect data that threads share',
    snippet: 'mutex',
    points: [
      ['The data is inside.', 'A thread reaches it only while it holds the mutex.'],
      ['Unlocked by itself.', 'The guard goes away at the end of the block, and the mutex is free.'],
      ['With inheritance.', 'A thread that holds up a more urgent one runs at its priority.'],
    ],
    url: '/docs/kernel/primitives#mutex',
  },
  {
    name: 'Queue',
    need: 'Hand over values in order',
    snippet: 'queue',
    points: [
      ['A fixed number of places.', 'Here there are eight, set aside when the program is built.'],
      ['Nothing is lost unnoticed.', 'If there is no room in time, the value comes back.'],
    ],
    url: '/docs/kernel/primitives#queue',
  },
  {
    name: 'Event flags',
    need: 'Wait for one or all of several conditions',
    snippet: 'flags',
    points: [
      ['32 flags in one object.', 'A thread waits for any of them, or for all that it names.'],
      ['They stay set.', 'Until a thread clears them.'],
    ],
    url: '/docs/kernel/primitives#event-flags',
  },
  {
    name: 'Notification',
    need: 'Wake one certain thread',
    snippet: 'notification',
    points: [
      ['Nothing to declare.', 'Every thread has 32 bits of its own.'],
      ['All at once.', 'The thread gets every bit that was set since the last time.'],
    ],
    url: '/docs/kernel/primitives#notifications',
  },
];

function Primitives() {
  const [chosen, setChosen] = useState(0);
  const { need, snippet, points, url } = primitives[chosen];
  return (
    <div className="au-flow-tabs">
      <div className="au-tabs" role="group" aria-label="Primitives">
        {primitives.map(({ name }, i) => (
          <button key={name} type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
            {name}
          </button>
        ))}
      </div>
      <div className="au-code au-primitive">
        <Snippet name={snippet} title={need} />
        <ol>
          {points.map(([title, text]) => (
            <li key={title}>
              <strong>{title}</strong> {text}
            </li>
          ))}
          <li>
            <Link to={url}>Read more</Link>
          </li>
        </ol>
      </div>
    </div>
  );
}

/* The functions of `crates/kernel/src/port.rs`, without the prefix `auris_port_`. */
const port: Array<[what: string, functions: string[]]> = [
  ['Switch threads', ['first_frame', 'start', 'reschedule']],
  ['Hold back interrupts', ['enter', 'exit']],
  ['Keep time, and rest', ['now', 'alarm', 'idle']],
  ['Write flash safely', ['enter_window', 'exit_window']],
  ['Small helpers', ['highest_bit', 'name']],
];

function Port() {
  return (
    <div className="au-dark au-port">
      <p className="au-port-side">
        <strong>Auris Kernel</strong>
        <span>The same code on every chip</span>
      </p>
      <ul>
        {port.map(([what, functions]) => (
          <li key={what}>
            <strong>{what}</strong>
            {functions.map((name) => (
              <code key={name}>{name}</code>
            ))}
          </li>
        ))}
      </ul>
      <div className="au-port-chips">
        <p className="au-port-side" data-on>
          <strong>The first port</strong>
          <span>Runs today, on one core</span>
        </p>
        <p className="au-port-side">
          <strong>RISC-V</strong>
          <span>The kernel builds for it. No chip runs it yet</span>
        </p>
      </div>
    </div>
  );
}

export default function Kernel() {
  return (
    <ProductPage
      name="Auris Kernel"
      headline="The base that everything stands on."
      lead="Written in Rust, the kernel decides which thread runs, wakes those that wait, and keeps the time. It knows no chip, never allocates memory, and rests when there is nothing to do."
      start={['Read about the kernel', '/docs/kernel']}
      hero={<PriorityInheritance />}
      closing={{
        title: 'Start with one thread.',
        text: 'Give it a stack and a priority. The kernel does the rest.',
      }}
    >
      <Section
        title="What it takes care of"
        text="Small rules that always hold, so that you can work out beforehand what your device will do."
      >
        <Points
          points={[
            {
              title: 'Who runs',
              text: '31 priorities, and the most urgent thread always goes first. Equal ones take turns of 10 ms.',
              url: '/docs/kernel/threads',
            },
            {
              title: 'When it runs',
              text: 'Time in microseconds, and a deadline for every wait. One alarm is set for the next event, instead of a periodic tick.',
              url: '/docs/kernel/time',
            },
            {
              title: 'What went wrong',
              text: 'A panic, an overrun stack or a hang at the start leaves a record that survives the reset.',
              url: '/docs/kernel/crash-records',
            },
            {
              title: 'How much stack is left',
              text: 'Each stack is checked at every switch, and the kernel knows how much of it was ever used.',
              url: '/docs/kernel/threads#stacks',
            },
            {
              title: 'When flash is written',
              text: 'Threads have to stand still for that moment. The kernel says when it begins, and how long it took.',
              url: '/docs/kernel/flash-windows',
            },
            {
              title: 'What it did',
              text: 'A trace holds the last 256 events: who ran, who waited, and who was woken.',
              url: '/docs/kernel/trace',
            },
          ]}
        />
      </Section>

      <Section
        title="Five ways to work together"
        text="Threads and interrupts need to tell each other things. Choose a way to see it in code. All of them are set aside when the program is built."
      >
        <Primitives />
      </Section>

      <Section
        title="A mistake that does not compile"
        text={
          <>
            An interrupt must never wait, or the whole device stands still. So every call that may wait
            asks for proof that it runs in a thread.{' '}
            <Link to="/docs/kernel/interrupts">Read about interrupts</Link>
          </>
        }
      >
        <div className="au-code au-compare">
          <Snippet name="handlerRefused" title="Refused by the compiler" />
          <Snippet name="handler" title="Compiles" />
        </div>
      </Section>

      <Section
        title="Twelve functions to a new chip"
        text={
          <>
            This is all that the kernel asks of a chip. Its start-up and its drivers come on top.{' '}
            <Link to="/docs/kernel/ports">Read about ports</Link>
          </>
        }
      >
        <Port />
      </Section>

      <Section
        title="Measured, with a limit"
        text={
          <>
            On the first board, with one core at 240 MHz. The times hold for 99 of 100 samples.{' '}
            <Link to="/docs/kernel/performance">See all results</Link>, or{' '}
            <Link to="/compare">compare the kernel with others</Link>
          </>
        }
      >
        <dl className="au-panels" data-count="3">
          {[
            ['4.0 µs', 'from one thread to the next. The limit is 5 µs'],
            ['5.2 µs', 'from an interrupt to the waiting thread, on an idle system. The limit is 20 µs'],
            ['3.3 KiB', 'of memory for the kernel, without stacks. The limit is 4 KiB'],
          ].map(([value, text]) => (
            <div key={value}>
              <dt>{value}</dt>
              <dd>{text}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Today
        works={[
          'Threads, time and deadlines',
          'All five ways to work together, and priority inheritance',
          'Interrupts of three levels that wake threads',
          'Stack checks, crash records, flash windows and the trace',
          'The first port, for one core of the ESP32, revision 3.0 or newer',
        ]}
        planned={[
          'The second core',
          'A port for a RISC-V chip',
          'The 24-hour stress run. The longest so far took 30 minutes and found no fault',
          'The stretch target of 2 µs for a switch',
        ]}
      />
    </ProductPage>
  );
}
