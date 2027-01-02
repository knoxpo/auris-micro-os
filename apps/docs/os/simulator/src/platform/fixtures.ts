// The demo home folder. Durable storage can start from this same tree.
export interface FixtureNode { name: string; children?: FixtureNode[]; text?: string; modified: string }

const file = (name: string, modified: string, text: string): FixtureNode => ({ name, modified, text });
const dir = (name: string, modified: string, children: FixtureNode[] = []): FixtureNode => ({ name, modified, children });

export const home: FixtureNode = dir('demo', '2027-01-02T09:00', [
  dir('Desktop', '2027-01-02T09:00'),
  dir('Documents', '2027-01-02T08:42', [
    dir('Research', '2026-12-29T17:20', [
      file('kernel-notes.md', '2026-12-29T17:20', '# Kernel notes\n\nResources are typed. A path names a resource, not a byte stream.\n'),
      file('reading-list.md', '2026-12-18T11:05', '# Reading list\n\n- Capability systems\n- Window managers\n'),
    ]),
    file('welcome.md', '2027-01-02T08:42', '# Welcome to Auris\n\nThis is a simulation running in your browser.\nThese files are samples, and a reload starts it again.\n'),
    file('field-journal.md', '2026-12-31T19:10', '# Field journal\n\nBasalt over shale, a thin seam of opal between them.\n'),
    file('packing-list.txt', '2026-12-27T07:55', 'hand lens\nnotebook\nsample bags\nwater\n'),
    file('shell-ideas.md', '2026-12-22T14:31', '# Shell ideas\n\nWorkspaces as layers. The one you stand on is the thickest.\n'),
  ]),
  dir('Downloads', '2026-12-30T16:03', [file('specimen-index.csv', '2026-12-30T16:03', 'id,mineral,hardness\n1,opal,6\n2,calcite,3\n')]),
  dir('Pictures', '2026-12-20T12:00'),
  dir('Projects', '2026-12-28T10:14', [
    dir('strata-survey', '2026-12-28T10:14', [
      file('readme.md', '2026-12-28T10:14', '# Strata survey\n\nMeasurements from the north face.\n'),
      file('layers.json', '2026-12-28T10:09', '{ "layers": ["soil", "shale", "basalt"] }\n'),
    ]),
  ]),
]);
