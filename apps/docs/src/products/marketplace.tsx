import { Blocks, Cable, Droplets, Gauge, Library, Lightbulb, type LucideIcon } from 'lucide-react';
import { Soon } from './soon';

const packages: Array<[LucideIcon, string]> = [
  [Cable, 'Drivers'],
  [Library, 'Libraries'],
  [Blocks, 'App parts'],
];
const devices: Array<[LucideIcon, string]> = [
  [Lightbulb, 'Your lamp'],
  [Droplets, 'Your pump'],
  [Gauge, 'Your sensor'],
];

function Card({ title, items }: { title: string; items: typeof packages }) {
  return (
    <div className="au-market-card">
      <h2>{title}</h2>
      <ul>
        {items.map(([Icon, label]) => (
          <li key={label}>
            <Icon aria-hidden="true" />
            {label}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Packages on one side, devices on the other, and the processor between them. */
export default function Marketplace() {
  return (
    <Soon
      name="Auris Marketplace"
      text="One place to find what others have built for Auris, and to bring it to your devices."
      links={[
        ['How packages are planned', '/packages'],
        ['See the drivers', '/micro-os/drivers'],
      ]}
      before={<Card title="Marketplace" items={packages} />}
      after={<Card title="Your devices" items={devices} />}
    />
  );
}
