import {
  ArrowLeft,
  ArrowRight,
  Cpu,
  House,
  Laptop,
  type LucideIcon,
  Network,
  RadioTower,
  Router,
  Server,
  Smartphone,
} from 'lucide-react';
import { type CSSProperties, useState } from 'react';
import type { Flow, Party } from './flows';
import { RadioLogo, type RadioName } from './radio-logo';

const icons: Record<Party, LucideIcon> = {
  device: Cpu,
  phone: Smartphone,
  computer: Laptop,
  router: Router,
  hub: House,
  mesh: Network,
  gateway: RadioTower,
  tower: RadioTower,
  server: Server,
};

/** Who tells whom what, from top to bottom. The chosen step is explained beside it. */
export function FlowView({ flow: { parties, steps } }: { flow: Flow }) {
  const [at, setAt] = useState(0);
  const step = steps[at];
  return (
    <div className="au-dark au-flow" style={{ '--au-parties': parties.length } as CSSProperties}>
      <div className="au-flow-picture">
        <div className="au-flow-parties" aria-hidden="true">
          {parties.map(([kind, name]) => {
            const Icon = icons[kind];
            return (
              <span key={name}>
                <Icon />
                {name}
              </span>
            );
          })}
        </div>
        <ol>
          {steps.map(({ title, from, to, both, message }, i) => (
            <li key={title}>
              <button
                type="button"
                aria-current={i === at ? 'step' : undefined}
                data-done={i < at || undefined}
                onClick={() => setAt(i)}
                aria-label={`${i + 1}. ${title}. ${parties[from][1]} ${both ? 'and' : 'to'} ${parties[to][1]}: ${message}`}
              >
                <span className="au-flow-title">
                  {i + 1}. {title}
                </span>
                <span
                  className="au-flow-arrow"
                  data-to={both ? 'both' : to > from ? 'right' : 'left'}
                  style={
                    {
                      '--au-from': Math.min(from, to),
                      '--au-span': Math.abs(to - from),
                    } as CSSProperties
                  }
                >
                  {message}
                </span>
              </button>
            </li>
          ))}
        </ol>
      </div>
      <div className="au-flow-text">
        <div role="status">
          <p className="au-flow-count">
            Step {at + 1} of {steps.length}
          </p>
          <h3>{step.title}</h3>
          <p>{step.text}</p>
          <p className="au-flow-wrong">
            <strong>If it goes wrong</strong>
            {step.wrong}
          </p>
        </div>
        <div className="au-flow-act">
          <button
            type="button"
            className="au-button"
            aria-label="The step before"
            disabled={at === 0}
            onClick={() => setAt(at - 1)}
          >
            <ArrowLeft />
          </button>
          <button
            type="button"
            className="au-button"
            data-primary
            onClick={() => setAt((at + 1) % steps.length)}
          >
            {at + 1 < steps.length ? `Next: ${steps[at + 1].title}` : 'From the start'}
            {at + 1 < steps.length && <ArrowRight />}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Several ways, one at a time. */
export function FlowTabs({ flows }: { flows: Array<{ name: string; flow: Flow; text?: string; logo?: RadioName }> }) {
  const [chosen, setChosen] = useState(0);
  const { name, flow, text } = flows[chosen];
  return (
    <div className="au-flow-tabs">
      <div className="au-tabs" role="group" aria-label="Ways">
        {flows.map((entry, i) => (
          <button key={entry.name} type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
            {entry.logo && <RadioLogo of={entry.logo} />}
            {entry.name}
          </button>
        ))}
      </div>
      {text && <p className="au-flow-about">{text}</p>}
      <FlowView key={name} flow={flow} />
    </div>
  );
}
