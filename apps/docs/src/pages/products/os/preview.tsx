import { Laptop, Maximize2, Smartphone, Square, Tablet, ZoomIn } from 'lucide-react';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { type Device, devices, simulator, visitorDevice } from '@/data/simulator';

const icons = { desktop: Laptop, tablet: Tablet, phone: Smartphone };
/** Keys in each row, by their width. Only a drawing. */
const rows = [
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1.5],
  [1.5, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
  [1.8, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1.8],
  [2.3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.3],
  [1, 1, 1, 1.3, 5.6, 1.3, 1, 1, 1, 1],
];

type State = 'loading' | 'ready' | 'missing';

/**
 * The simulation on the screen of a laptop, a tablet or a phone, and the tours that play in it. It starts on the device that
 * the visitor has. Changing it gives the same frame another size, so what is open in there stays open and finds its new place.
 */
export function Preview() {
  const body = useRef<HTMLDivElement>(null);
  const glass = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const [near, setNear] = useState(false);
  const [state, setState] = useState<State>('loading');
  const [device, setDevice] = useState<Device>(visitorDevice);
  const { width, height, tours } = devices[device];
  const [playing, setPlaying] = useState<string | null>(null);
  const [text, setText] = useState('');
  /** Only what somebody asked for is read aloud, so not the tour that plays by itself. */
  const [asked, setAsked] = useState(false);
  const [large, setLarge] = useState(false);
  const send = (message: object) => frame.current?.contentWindow?.postMessage(message, location.origin);
  const play = (tour: string) => {
    setPlaying(tour);
    setText('');
    send({ auris: 'play', tour });
  };

  /** Plays a tour where it can be seen: the buttons may be far below the top of a tall screen. */
  const watch = (tour: string) => {
    setAsked(true);
    setLarge(false);
    play(tour);
    const { top, bottom } = (body.current as HTMLDivElement).getBoundingClientRect();
    if (top < 100 || bottom > innerHeight) body.current?.scrollIntoView({ block: 'end', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  };
  const change = (to: Device) => {
    if (to === device) return;
    if (playing) send({ auris: 'stop' });
    setPlaying(null);
    setText('');
    setDevice(to);
  };

  useLayoutEffect(() => {
    const element = glass.current as HTMLDivElement;
    const fit = () => element.style.setProperty('--au-screen', String(element.clientWidth / width));
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(element);
    return () => sizes.disconnect();
  }, [width]);

  const before = useRef(device);
  useEffect(() => {
    if (before.current === device) return;
    before.current = device;
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches)
      body.current?.animate([{ opacity: 0, scale: 0.97 }, { opacity: 1, scale: 1 }], { duration: 450, easing: 'cubic-bezier(.16, 1, .3, 1)' });
  }, [device]);

  useEffect(() => {
    // The lid opens, and the simulation loads, once the laptop can be seen. A closed lid has almost no height, so the body is watched.
    const seen = new IntersectionObserver(([entry]) => entry.isIntersecting && setNear(true), { threshold: 0.1 });
    seen.observe(body.current as HTMLDivElement);
    return () => seen.disconnect();
  }, []);

  // The tour that plays by itself, once.
  const first = useRef(tours[0][0]);
  first.current = tours[0][0];
  useEffect(() => {
    if (!near) return;
    const late = setTimeout(() => setState((now) => (now === 'loading' ? 'missing' : now)), 15000);
    const onMessage = ({ source, data }: MessageEvent) => {
      if (source !== frame.current?.contentWindow || typeof data !== 'object' || !data) return;
      if (data.auris === 'ready') {
        setState('ready');
        if (!matchMedia('(prefers-reduced-motion: reduce)').matches) play(first.current);
      }
      if (data.auris === 'step') setText(String(data.text));
      if (data.auris === 'end')
        setPlaying((now) => {
          // A tour that was replaced by another one also ends.
          if (now !== data.tour) return now;
          setText(data.done ? 'That is the idea. Look around yourself, or choose another one.' : 'Stopped. Look around yourself, or choose another one.');
          return null;
        });
    };
    addEventListener('message', onMessage);
    return () => {
      clearTimeout(late);
      removeEventListener('message', onMessage);
    };
  }, [near]);

  return (
    <div className="au-laptop" data-device={device} data-open={near || undefined} data-large={(large && device === 'desktop') || undefined}>
      <div className="au-wire-choice" role="group" aria-label="Show the preview on">
        {(Object.keys(devices) as Device[]).map((id) => {
          const Icon = icons[id];
          return (
            <button key={id} type="button" aria-pressed={id === device} onClick={() => change(id)}>
              <Icon aria-hidden="true" />
              {devices[id].name}
            </button>
          );
        })}
      </div>
      <p className="au-laptop-say" role="status" aria-live={asked ? 'polite' : 'off'}>
        {text || (playing ? 'One moment.' : 'Choose a demonstration.')}
      </p>
      <div className="au-laptop-room">
      <div ref={body} className="au-laptop-body">
        <div className="au-laptop-lid">
          <i className="au-laptop-camera" aria-hidden="true" />
          <div ref={glass} className="au-laptop-screen" style={{ aspectRatio: `${width} / ${height}` }}>
            {near && <iframe ref={frame} src={simulator} title="The vision for the Auris OS desktop, simulated" width={width} height={height} data-ready={state === 'ready' || undefined} />}
            {state === 'missing' && (
              <p>
                The preview did not load here. <a href={simulator}>Open it in its own window</a>
              </p>
            )}
          </div>
        </div>
        <div className="au-laptop-deck" aria-hidden="true">
          <div className="au-laptop-keys">
            {rows.map((keys, row) => (
              <div key={row}>
                {keys.map((width, key) => (
                  <i key={key} style={{ flexGrow: width }} />
                ))}
              </div>
            ))}
          </div>
          <div className="au-laptop-pad" />
        </div>
        <div className="au-laptop-front" aria-hidden="true" />
      </div>
      </div>

      <div className="au-laptop-tours" role="group" aria-label="Demonstrations">
        {tours.map(([id, name]) => (
          <button key={id} type="button" aria-pressed={playing === id} disabled={state !== 'ready'} onClick={() => (playing === id ? send({ auris: 'stop' }) : watch(id))}>
            {name}
            {playing === id && <Square aria-hidden="true" />}
          </button>
        ))}
      </div>
      {device === 'desktop' && (
        <button type="button" className="au-button au-laptop-larger" aria-pressed={large} onClick={() => setLarge(!large)}>
          <ZoomIn aria-hidden="true" />
          Make it larger
        </button>
      )}
      <a className="au-button" href={simulator}>
        <Maximize2 aria-hidden="true" />
        See the vision full screen
      </a>
    </div>
  );
}
