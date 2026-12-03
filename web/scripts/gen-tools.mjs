import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { cplBin } from './cpl-bin.mjs';

const cpl = cplBin();
const run = (...args) => execFileSync(cpl, args, { encoding: 'utf8' });

// The CLI's own contract (spec/tools/cli.md): `--help --json` and `--version`.
const { commands } = JSON.parse(run('--help', '--json'));
const missing = commands.filter((c) => !c.help).map((c) => c.name);
if (missing.length) console.warn(`gen-tools: no --help for ${missing.join(', ')}`);

const version = run('--version').trim();
mkdirSync('content/generated', { recursive: true });
writeFileSync('content/generated/cli.json', `${JSON.stringify({ version, commands }, null, 2)}\n`);
console.log(`gen-tools: ${commands.length} commands (${version})`);
