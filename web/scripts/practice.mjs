// Generates the practice table in content/learn/practice/index.mdx and the
// sidebar order in meta.json from each problem's frontmatter (`level`,
// `chapter`, `teaches`), so the two can't disagree with the problems or drift
// out of chapter order. Problems with the same chapter keep meta.json's order.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = join(dirname(dirname(fileURLToPath(import.meta.url))), 'content/learn/practice');
const metaPath = join(dir, 'meta.json');
const meta = JSON.parse(readFileSync(metaPath, 'utf8'));
const field = (fm, key, file) => {
  const m = new RegExp(`^${key}: (.+)$`, 'm').exec(fm);
  if (!m) throw new Error(`practice: ${file} has no \`${key}:\` in its frontmatter`);
  return m[1].startsWith('"') ? JSON.parse(m[1]) : m[1];
};
const problems = readdirSync(dir)
  .filter((f) => f.endsWith('.mdx') && f !== 'index.mdx')
  .map((f) => {
    const fm = /^---\n([\s\S]*?)\n---\n/.exec(readFileSync(join(dir, f), 'utf8'))[1];
    const slug = f.slice(0, -4);
    const chapter = Number(field(fm, 'chapter', f));
    if (!Number.isInteger(chapter)) throw new Error(`practice: ${f}: chapter must be a number`);
    return { slug, title: field(fm, 'title', f), level: field(fm, 'level', f), teaches: field(fm, 'teaches', f), chapter };
  });
const before = (s) => (meta.pages.indexOf(s) + 1 || Infinity);
problems.sort((a, b) => a.chapter - b.chapter || before(a.slug) - before(b.slug) || a.slug.localeCompare(b.slug));

const read = join(dir, '../read');
const chapters = JSON.parse(readFileSync(join(read, 'meta.json'), 'utf8')).pages;
const course = chapters.map((slug, i) => {
  const file = join(read, `${slug}.mdx`);
  const text = readFileSync(file, 'utf8');
  const title = field(text, 'title', file);
  const exercises = problems.filter((p) => p.chapter === i + 1).map(({ slug, title }) => ({ slug, title }));
  if (exercises.length < 2) throw new Error(`practice: ${slug} needs at least two graded exercises`);
  for (const [, id] of text.matchAll(/<Judge id="([^"]+)"/g)) {
    if (!exercises.some((p) => p.slug === id)) throw new Error(`practice: ${id} should count toward ${slug}`);
  }
  return { slug, title, exercises };
});
for (const p of problems) {
  if (!course[p.chapter - 1]) throw new Error(`practice: ${p.slug} has no chapter ${p.chapter}`);
}
const coursePath = join(dir, '../../../lib/course.json');
writeFileSync(coursePath, `[\n${course.map((c) => `  ${JSON.stringify(c)}`).join(',\n')}\n]\n`);

const table = [
  '| Problem | Level | Teaches | After chapter |',
  '|---|---|---|---|',
  ...problems.map((p) => `| [${p.title}](/learn/practice/${p.slug}) | ${p.level} | ${p.teaches} | ${p.chapter} |`),
].join('\n');
const indexPath = join(dir, 'index.mdx');
const index = readFileSync(indexPath, 'utf8');
const next = index.replace(/\| Problem \|[^\n]*\n(?:\|[^\n]*\n?)*/, `${table}\n`);
if (next !== index) writeFileSync(indexPath, next);
const pages = problems.map((p) => p.slug);
if (JSON.stringify(pages) !== JSON.stringify(meta.pages)) writeFileSync(metaPath, `${JSON.stringify({ ...meta, pages })}\n`);
console.log(`practice: ${problems.length} problems`);
