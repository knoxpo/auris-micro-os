import { Popover, PopoverContent, PopoverTrigger } from 'fumadocs-ui/components/ui/popover';
import { ArrowUpRight, Check, ChevronDown, Copy, FileText, Pencil, Sparkles } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';
import { ais, questionAbout } from '@/lib/ask';
import { markdownPath, type Page } from '@/lib/model';
import { repository } from '@/data/products';

/** Copies a text, and says for a while how that went. */
function useClipboard() {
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

type CopyText = ReturnType<typeof useClipboard>[1];

function Row({ icon, title, text, away }: { icon: ReactNode; title: string; text: string; away?: boolean }) {
  return (
    <>
      <span className="au-tools-icon">{icon}</span>
      <span>
        <strong>
          {title}
          {away && <ArrowUpRight aria-hidden="true" />}
        </strong>
        <small>{text}</small>
      </span>
    </>
  );
}

/** Every AI that can read the page, each with its own way to get the question. */
function Assistants({ page, copy, close }: { page: Page; copy: CopyText; close: () => void }) {
  const question = questionAbout(markdownPath(page.url));
  return ais.map(({ name, url, paste, logo }) => (
    <a
      key={name}
      href={url(encodeURIComponent(question))}
      target="_blank"
      rel="noreferrer"
      onClick={() => {
        if (paste) copy(question, 'Question copied');
        close();
      }}
    >
      <Row
        icon={
          <svg viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd" aria-hidden="true">
            <path d={logo} />
          </svg>
        }
        title={`Open in ${name}`}
        text={paste ? 'Copies a question for you to paste' : `Ask ${name} about this page`}
        away
      />
    </a>
  ));
}

/** Beside the title: copies the page, and has a menu with everything else to do with it. */
export function CopyPage({ page }: { page: Page }) {
  const [open, setOpen] = useState(false);
  const [said, copy] = useClipboard();
  const close = () => setOpen(false);
  const address = `${import.meta.env.BASE_URL}${markdownPath(page.url).slice(1)}`;
  const copyPage = () => {
    const markdown = async () => {
      const response = await fetch(address);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return response.text();
    };
    copy(markdown(), 'Copied');
    close();
  };
  return (
    <div className="au-copy-page not-prose">
      <button type="button" onClick={copyPage}>
        {said && said !== 'Could not copy' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
        <span role="status">{said || 'Copy page'}</span>
      </button>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger aria-label="More ways to use this page">
          <ChevronDown aria-hidden="true" />
        </PopoverTrigger>
        <PopoverContent className="au-tools" align="end">
          <button type="button" onClick={copyPage}>
            <Row icon={<Copy aria-hidden="true" />} title="Copy page" text="Markdown, ready to paste into an AI" />
          </button>
          <a href={address} target="_blank" rel="noreferrer" onClick={close}>
            <Row icon={<FileText aria-hidden="true" />} title="View as Markdown" text="This page as plain text" />
          </a>
          <a href={`${repository}/blob/main/${page.source}`} target="_blank" rel="noreferrer" onClick={close}>
            <Row icon={<Pencil aria-hidden="true" />} title="Edit on GitHub" text="Correct or improve this page" away />
          </a>
          <hr />
          <Assistants page={page} copy={copy} close={close} />
        </PopoverContent>
      </Popover>
    </div>
  );
}

/** In the corner of the window, for a question that comes up while reading. */
export function AskAi({ page }: { page: Page }) {
  const [open, setOpen] = useState(false);
  const [said, copy] = useClipboard();
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger className="au-ask-ai">
        <Sparkles aria-hidden="true" />
        <span role="status">{said || 'Ask AI'}</span>
      </PopoverTrigger>
      <PopoverContent className="au-tools" align="end" side="top">
        <Assistants page={page} copy={copy} close={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  );
}
