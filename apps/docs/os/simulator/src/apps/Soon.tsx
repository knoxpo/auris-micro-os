import { AppIcon } from '../prism/icons.tsx';

/** Stand-in for apps that are still to come, so the dock and home screen behave like the real thing. */
export const soon = (id: string, name: string, line: string) =>
  function Soon() {
    return <div className="soon"><AppIcon id={id} size={88} /><h2>{name}</h2><p>{line}</p><p className="hint">Coming soon</p></div>;
  };
