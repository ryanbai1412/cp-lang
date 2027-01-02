import type { ComponentProps } from 'react';
import { Textarea } from './textarea';

// Source, test data and workspace metadata are never identity fields.
// Browsers and 1Password use independent autofill hints.
const hints = { autoComplete: 'off', 'data-1p-ignore': '' };

export function EditorInput(props: ComponentProps<'input'>) {
  return <input {...hints} {...props} />;
}

export function EditorTextarea(props: ComponentProps<'textarea'>) {
  return <Textarea {...hints} {...props} />;
}
