import { repository } from './products';

/**
 * The release that `/install` offers. Set `published` when its page on GitHub is public: then the
 * commands can be copied and the files can be loaded. `docs/releases/` has the text of each release.
 */
export const release = { version: '0.1.0-preview.1', published: false };

const files = `${repository}/releases/download/v${release.version}`;

/** The same commands as in docs/install.md. */
export const ways = [
  {
    name: 'macOS',
    prompt: '$',
    command: `curl -fsSL ${files}/install.sh | sh`,
    note: 'For Macs with Apple silicon.',
  },
  {
    name: 'Linux',
    prompt: '$',
    command: `curl -fsSL ${files}/install.sh | sh`,
    note: 'For x64 and arm64.',
  },
  {
    name: 'Windows',
    prompt: '>',
    command: `irm ${files}/install.ps1 | iex`,
    note: 'For x64, in PowerShell 5.1 or newer.',
  },
  {
    name: 'npm',
    prompt: '$',
    command: 'npm install -g @auris-os/auris@preview',
    note: 'For the same systems, with Node 18 or newer.',
  },
];

/** The files of a release, as `scripts/release.py` names them. */
export const downloads = [
  ['macOS', 'Apple silicon', 'aarch64-apple-darwin.tar.gz'],
  ['Linux', 'x64', 'x86_64-unknown-linux-musl.tar.gz'],
  ['Linux', 'arm64', 'aarch64-unknown-linux-musl.tar.gz'],
  ['Windows', 'x64', 'x86_64-pc-windows-msvc.zip'],
].map(([system, processor, ending]) => {
  const file = `auris-${release.version}-${ending}`;
  return { system, processor, file, url: `${files}/${file}` };
});

/** What works without a release. */
export const fromSource = [
  {
    title: 'Mac with Apple silicon',
    text: 'The script installs the compilers and tools in fixed versions. It needs no password.',
    lines: [`git clone ${repository}.git`, 'cd auris-micro-os', 'scripts/setup.sh', 'cargo build -p auris-cli'],
  },
  {
    title: 'Linux and Windows',
    text: 'Install Git and Rust first. The last line gets the compiler for the board, and asks before it does.',
    lines: [`git clone ${repository}.git`, 'cd auris-micro-os', 'cargo build -p auris-cli', 'target/debug/auris setup'],
  },
];
