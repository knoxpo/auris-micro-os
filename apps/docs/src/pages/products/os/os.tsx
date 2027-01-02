import { Circle, Eye } from 'lucide-react';
import { Link } from 'react-router';
import { ModuleMark } from '@/components/marks';
import { Section, SiteLayout } from '@/components/product';
import { products } from '@/data/products';
import { simulator } from '@/data/simulator';
import { Preview } from './preview';
import { Screens } from './screens';

const product = products.find(({ name }) => name === 'Auris OS') ?? products[0];

/** What the simulation shows of the vision, and what has to be built. Neither is a product yet, so nothing is marked as working. */
const states = [
  {
    title: 'Shown in the preview',
    Icon: Eye,
    items: [
      'Windows that move, resize, snap and remember their place',
      'Workspaces, an overview, an app launcher and a dock on any side',
      'Files to look through, and an editor for one note',
      'Login, lock, sleep, restart and shut down',
      'Light and dark, and ways to turn off motion and transparency',
    ],
  },
  {
    title: 'Still to be built',
    Icon: Circle,
    items: [
      'The operating system itself, with its own kernel',
      'Files of your own. The preview has samples, and a reload starts it again',
      'Terminal and Monitor. In the preview they are empty',
      'A version to install on a computer',
    ],
  },
];

/** Coming soon. The vision for the desktop is on the screen of a laptop, a tablet or a phone, as a simulation. Nothing here may read as a released product. */
export default function Os() {
  return (
    <SiteLayout title={product.title}>
      <section className="au-os">
        <header>
          <p className="au-product-name">
            <span className="size-9 flex-none">
              <ModuleMark name={product.name} />
            </span>
            {product.name}
          </p>
          <h1>Coming soon.</h1>
          <p>
            Auris OS will be an operating system with a kernel of its own. There is nothing to install yet. This is our vision
            for its desktop, as a simulation you can look around in.
          </p>
        </header>
        <Preview />
      </section>
      <div className="au-wide au-sections">
        <Section title="One system, three screens" text="The vision is one desktop that fits every screen. The same parts find a new place, and nothing you have open is lost.">
          <Screens />
        </Section>
        <Section title="A vision, not a release" text="The preview helps us find out what the desktop should be. It is a web page, and does not touch your computer.">
          <div className="au-panels" data-count="2">
            {states.map(({ title, Icon, items }) => (
              <div key={title} className="au-state" data-state="Planned">
                <h3>{title}</h3>
                <ul>
                  {items.map((item) => (
                    <li key={item}>
                      <Icon aria-hidden="true" />
                      {item}
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </div>
        </Section>
        <section className="au-closing">
          <h2>See the whole vision</h2>
          <p>Auris OS is coming soon. Until then, the preview can fill the screen you are on.</p>
          <div className="mt-2 flex flex-wrap justify-center gap-3">
            <a href={simulator} className="au-button" data-primary>
              Open the preview
            </a>
            <Link to="/micro-os" className="au-button">
              See Auris Micro OS
            </Link>
          </div>
        </section>
      </div>
    </SiteLayout>
  );
}
