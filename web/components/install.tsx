import facts from '@/lib/facts.json';

const steps = `${facts.install.clone}\n${facts.install.source}`;

/** How to install `cpl` today, from lib/facts.json, so every page that shows it agrees. */
export function Install() {
  return (
    <pre tabIndex={0} className="my-3 overflow-x-auto rounded-md border bg-fd-muted/40 p-3 text-sm">
      <code>{steps}</code>
    </pre>
  );
}

/** As markdown, for llms-full.txt. */
export const installMarkdown = () => `\`\`\`sh\n${steps}\n\`\`\``;
