import { useState } from 'react';
import { Link } from 'react-router';
import { Section } from './product';

type Share = 'same' | 'new' | 'done';
const words: Record<Share, string> = { same: 'Stays the same', new: 'New', done: 'There today' };

/** What a system is made of, from the top down. */
export const parts = [
  'Your program',
  'The auris package',
  'Device drivers',
  'Kernel',
  'Board port',
  'Chip drivers',
  'Board file',
];

/** The ways to a board, and the parts that each one needs. The rest stays the same. */
export const ways: Array<{
  name: string;
  state: string;
  title: string;
  text: string;
  url: string;
  link: string;
  needs: Record<string, Share>;
}> = [
  {
    name: 'The first board',
    state: 'Runs today',
    title: 'One port to prove it',
    text: 'The first port is for the ESP32. Everything that we measure is measured there, so that the next port has something to match.',
    url: '/docs/boards',
    link: 'About the first board',
    needs: { 'Board port': 'done', 'Chip drivers': 'done', 'Board file': 'done' },
  },
  {
    name: 'Your own board',
    state: 'In development',
    title: 'Describe the wiring',
    text: 'Your board has a chip that Auris knows, with your own parts around it. A board file says what is on which pin, and the build checks it.',
    url: '/docs/boards/board-files',
    link: 'About board files',
    needs: { 'Board file': 'new' },
  },
  {
    name: 'Another chip',
    state: 'Planned, RISC-V first',
    title: 'Add a port below',
    text: 'A port fills in one short list of functions, and the drivers of the chip do the rest. The kernel already builds for RISC-V, and a board with it is planned.',
    url: '/docs/how-it-works',
    link: 'How a port works',
    needs: { 'Board port': 'new', 'Chip drivers': 'new', 'Board file': 'new' },
  },
];

/** One system for many boards: what a different board changes, and what it does not. */
export function Boards() {
  const [chosen, setChosen] = useState(ways[2]);
  return (
    <Section
      id="boards"
      title="Your board, your choice"
      text="Auris is meant for many boards, not for one. What you write stays, and only the layers at the bottom change."
    >
      <div className="au-boards">
        <div className="au-boards-ways" role="group" aria-label="Choose a board">
          {ways.map((way) => (
            <button
              key={way.name}
              type="button"
              aria-pressed={way === chosen}
              onClick={() => setChosen(way)}
            >
              <strong>{way.name}</strong>
              <span>{way.state}</span>
            </button>
          ))}
        </div>
        <div className="au-dark" role="status">
          <div className="au-boards-text">
            <h3>{chosen.title}</h3>
            <p>{chosen.text}</p>
            <Link to={chosen.url}>{chosen.link}</Link>
          </div>
          <ol>
            {parts.map((part) => {
              const share = chosen.needs[part] ?? 'same';
              return (
                <li key={part} data-share={share}>
                  <span>{part}</span>
                  <span>{words[share]}</span>
                </li>
              );
            })}
          </ol>
        </div>
      </div>
    </Section>
  );
}
