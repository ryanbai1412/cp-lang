import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Status } from '@/components/status-badge';

export const gate: Record<string, { status: Status; ran?: boolean }> =
  JSON.parse(readFileSync(join(process.cwd(), '.gate/status.json'), 'utf8'));
