import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Status } from '@/components/status-badge';

const preview = process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1';
const statusFile = preview ? 'generated/play-status.json' : '.gate/status.json';

export const gate: Record<string, { status: Status; ran?: boolean }> =
  JSON.parse(readFileSync(join(process.cwd(), statusFile), 'utf8'));
