import { useEffect, useState } from 'react';

/** Copies a text, and says for a while how that went. */
export function useClipboard() {
  const [said, setSaid] = useState('');
  useEffect(() => {
    if (!said) return;
    const timer = setTimeout(() => setSaid(''), 4000);
    return () => clearTimeout(timer);
  }, [said]);
  const copy = async (text: Promise<string> | string, done: string) => {
    try {
      await navigator.clipboard.writeText(await text);
      setSaid(done);
    } catch {
      setSaid('Could not copy');
    }
  };
  return [said, copy] as const;
}
