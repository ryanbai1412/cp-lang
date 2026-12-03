import cli from '@/content/generated/cli.json';

export interface Command {
  name: string;
  /** The usage line, starting with `cpl` (`cpl run [--json] FILE [INPUT]`). */
  usage: string;
  summary: string;
  help: string | null;
}

export const tools = cli as { version: string; commands: Command[] };

// Commands not listed here are shown under Other, so a new command appears before it is grouped.
export const groups: { title: string; names: string[] }[] = [
  { title: 'Write and run', names: ['check', 'run', 'fmt'] },
  { title: 'Editors', names: ['lsp'] },
];
