import { Download } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { downloads, release, ways } from '@/data/install';
import { Command, Points, Section, SiteLayout, Traces } from '@/components/product';
import { installPage, repository } from '@/data/products';

/** The way for the computer that the reader has. */
function here() {
  if (/Windows/.test(navigator.userAgent)) return 'Windows';
  return /Linux|Android/.test(navigator.userAgent) ? 'Linux' : 'macOS';
}

function Ways() {
  const [name, setName] = useState(here);
  const way = ways.find((entry) => entry.name === name) ?? ways[0];
  return (
    <div className="au-dark au-install">
      <p className="au-dark-title">
        <span>Auris {release.version}</span>
        {!release.published && <span className="au-soon">Coming soon</span>}
      </p>
      <div className="au-choices" role="group" aria-label="Install on">
        {ways.map((entry) => (
          <button
            key={entry.name}
            type="button"
            aria-pressed={entry === way}
            onClick={() => setName(entry.name)}
          >
            {entry.name}
          </button>
        ))}
      </div>
      <div role="status">
        <Command command={way.command} prompt={way.prompt} soon={!release.published} />
        <p className="faint">
          {way.note}{' '}
          {!release.published && 'This line does not work yet. It will when the first preview is out.'}
        </p>
      </div>
    </div>
  );
}

export default function Install() {
  return (
    <SiteLayout title={installPage.title}>
      <section className="au-product">
        <Traces />
        <div className="au-wide">
          <div className="au-product-text">
            <h1>Install Auris.</h1>
            <p>
              One line will bring the auris command to your computer.
              {!release.published &&
                ' The first preview is prepared, but not out yet.'}
            </p>
            <div className="flex flex-wrap gap-3">
              <Link to="/docs/installation" className="au-button" data-primary>
                Read the guide
              </Link>
              <a href={`${repository}/releases`} className="au-button">
                Releases on GitHub
              </a>
            </div>
          </div>
          <Ways />
        </div>
      </section>
      <div className="au-wide au-sections">
        <Section
          id="downloads"
          chip={release.published ? undefined : 'Coming soon'}
          title="Downloads"
          text={`The files of ${release.version}, one for each system. The install script chooses the right one, so you need these only to do it by hand.`}
        >
          <div className="au-compared au-downloads" tabIndex={0} role="region" aria-label="Downloads">
            <table>
              <thead>
                <tr>
                  <th scope="col">System</th>
                  <th scope="col">Processor</th>
                  <th scope="col">File</th>
                </tr>
              </thead>
              <tbody>
                {downloads.map(({ system, processor, file, url }) => (
                  <tr key={file}>
                    <th scope="row">{system}</th>
                    <td>{processor}</td>
                    <td>
                      {release.published ? (
                        <a href={url}>
                          <Download aria-hidden="true" /> {file}
                        </a>
                      ) : (
                        file
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="faint">
            There is nothing for Macs with an Intel processor, and nothing yet for Windows on ARM.
          </p>
        </Section>

        <Section
          title="What the script does"
          text={
            <>
              You can read it before you run it:{' '}
              <a href={`${repository}/blob/main/scripts/install.sh`}>install.sh</a> for macOS and Linux,{' '}
              <a href={`${repository}/blob/main/scripts/install.ps1`}>install.ps1</a> for Windows.
            </>
          }
        >
          <dl className="au-panels au-facts" data-count="3">
            {[
              ['It checks first', 'It compares the checksum and starts the command once, before it puts it in its place.'],
              ['It asks', 'It needs no administrator rights, and asks before it changes a file of your shell.'],
              ['It can undo it', 'Everything is in one folder, .auris in your home folder. With --uninstall, it removes the command again.'],
            ].map(([title, text]) => (
              <div key={title}>
                <dt>{title}</dt>
                <dd>{text}</dd>
              </div>
            ))}
          </dl>
        </Section>

        <Section title="After that" text="Three steps from the command to a running board.">
          <Points
            points={[
              {
                title: 'auris setup',
                text: 'Gets the compiler and the tools for your board. It shows what it will load, then asks.',
                url: '/docs/cli/setup',
              },
              { title: 'auris new', text: 'Creates a project that builds as it is.', url: '/docs/cli/new' },
              {
                title: 'auris flash',
                text: 'Builds it, writes it to the board and restarts the board.',
                url: '/docs/cli/flash',
              },
            ]}
          />
        </Section>
      </div>
    </SiteLayout>
  );
}
