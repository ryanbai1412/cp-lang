// Keep the compiler's text copyable, including line breaks. Only link codes
// in diagnostic headers, never a code-shaped value in a message or locals.
export function DiagnosticText({ text }: { text: string }) {
  const headers = /^(?:(?:error|warning|note|hint)\[|trap: |(?:Generator|Brute|Solution) (?:line \d+|draw helper) · )([EWR]\d{4})\b/gm;
  const parts = [];
  let offset = 0;
  for (const match of text.matchAll(headers)) {
    const code = match[1];
    const end = match.index + match[0].length;
    parts.push(text.slice(offset, end - code.length), <DiagnosticLink key={end} code={code} />);
    offset = end;
  }
  return offset ? [...parts, text.slice(offset)] : text;
}

export function DiagnosticLink({ code }: { code: string }) {
  return <a href={`/errors/${code}`} target="_blank" rel="noopener" className="underline underline-offset-2"
    aria-label={`Explain ${code} in a new tab`}>{code}</a>;
}
