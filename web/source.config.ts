import { readFileSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import { defineConfig, defineDocs } from 'fumadocs-mdx/config';
import { decisionHrefs } from './lib/decisions';
import rehypeKatex from 'rehype-katex';
import remarkMath from 'remark-math';
import { hastToHtml } from 'shiki';

const cpGrammar = JSON.parse(
  readFileSync(resolve(process.cwd(), '../editors/vscode/syntaxes/cp.tmLanguage.json'), 'utf8'),
);

// Loading every highlighted reference example at once exhausts Next's dev heap.
const preview = process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1';
export const docs = defineDocs({ dir: 'content/docs', docs: { async: preview } });
export const learn = defineDocs({ dir: 'content/learn' });

type Node = { type: string; lang?: string; meta?: string | null; value?: string; children?: Node[]; tagName?: string };

// A `//---` line splits a fence into a setup, shown collapsed, and the code shown.
function sourceAttrs(value = '') {
  const attr = (name: string, value: string) => ({ type: 'mdxJsxAttribute', name, value });
  const i = value.indexOf('\n//---\n');
  return i < 0 ? [attr('source', value + '\n')] : [attr('setup', value.slice(0, i)), attr('source', value.slice(i + 7) + '\n')];
}

// A fence written ```cp run input="..." becomes a live <Runner>; the snippet gate reads the same fence.
// "decision 128", "decisions 53 and 61", and links into decisions.md on
// GitHub: each number that names an entry links to its page on /decisions.
const decided = decisionHrefs();
const cite = /\b([Dd]ecisions?) (\d+(?:\.\d+)?(?:(?:, | and | or )\d+(?:\.\d+)?)*)/g;
const github = /decisions\.md#(\d+)(?:-|$)/;
type MdNode = { type: string; value?: string; url?: string; children?: MdNode[] };
function remarkDecisions() {
  const walk = (node: MdNode) => {
    const gh = node.type === 'link' && github.exec(node.url ?? '');
    if (gh && decided.has(gh[1])) node.url = decided.get(gh[1]);
    if (!node.children || node.type === 'link' || node.type === 'heading') return;
    node.children = node.children.flatMap((child) => {
      if (child.type !== 'text' || !child.value) {
        walk(child);
        return [child];
      }
      const out: MdNode[] = [];
      let last = 0;
      for (const m of child.value.matchAll(cite)) {
        out.push({ type: 'text', value: child.value.slice(last, m.index) + m[1] + ' ' });
        for (const piece of m[2].split(/(, | and | or )/)) {
          out.push(
            decided.has(piece)
              ? { type: 'link', url: decided.get(piece), children: [{ type: 'text', value: piece }] }
              : /^\d/.test(piece)
                ? fail(piece)
                : { type: 'text', value: piece },
          );
        }
        last = m.index + m[0].length;
      }
      if (!out.length) return [child];
      out.push({ type: 'text', value: child.value.slice(last) });
      return out;
    });
  };
  let fail = (n: string): MdNode => {
    throw new Error(`decision ${n} is cited but decisions.md has no entry ${n}`);
  };
  return (tree: MdNode, file: { path?: string }) => {
    fail = (n) => {
      throw new Error(`${file.path}: decision ${n} is cited but decisions.md has no entry ${n}`);
    };
    walk(tree);
  };
}

function remarkRun() {
  const visit = (node: Node) => {
    node.children?.forEach((child, i) => {
      if (child.type === 'code' && child.lang === 'cp' && /(^|\s)run(\s|$)/.test(child.meta ?? '')) {
        const stdin = /\binput="([^"]*)"/.exec(child.meta ?? '')?.[1]?.replace(/\\n/g, '\n') ?? '';
        const attr = (name: string, value: string) => ({ type: 'mdxJsxAttribute', name, value });
        node.children![i] = {
          type: 'mdxJsxFlowElement',
          name: 'Runner',
          attributes: [...sourceAttrs(child.value), attr('stdin', stdin), attr('status', /\brejects=[ER]\d{4}\b/.test(child.meta ?? '') ? 'rejects' : 'runs'), ...(/(^|\s)compact(\s|$)/.test(child.meta ?? '') ? [{ type: 'mdxJsxAttribute', name: 'compact', value: null }] : [])],
          children: [],
        } as Node;
      } else visit(child);
    });
  };
  return (tree: Node) => visit(tree);
}

function libraryPage(path: string) {
  return relative(process.cwd(), path).replaceAll('\\', '/').startsWith('content/docs/ref/std/');
}

// MDX is cached independently of the compiler. Keep just the fence's gate id
// (its number among the file's fences as gate.mjs matches them) and look it up at render.
function remarkLive() {
  return (tree: Node, file: { path: string; value: unknown }) => {
    if (preview && libraryPage(file.path)) return;
    const page = relative(process.cwd(), file.path);
    const fences = [...String(file.value).matchAll(/^```cp((?:[ \t][^\n]*)?)\n([\s\S]*?)^```/gm)].map((m) => m[2]);
    let next = 0;
    const visit = (node: Node) => {
      node.children?.forEach((child, i) => {
        if (child.type === 'code' && child.lang === 'cp') {
          const k = fences.indexOf(`${child.value}\n`, next);
          if (k < 0) return;
          next = k + 1;
          if (/(^|\s)run(\s|$)/.test(child.meta ?? '')) return;
          const stdin = /\binput="([^"]*)"/.exec(child.meta ?? '')?.[1]?.replace(/\\n/g, '\n') ?? '';
          const attr = (name: string, value: string) => ({ type: 'mdxJsxAttribute', name, value });
          node.children![i] = {
            type: 'mdxJsxFlowElement',
            name: 'GatedCode',
            attributes: [attr('fence', `${page}#${k + 1}`), attr('source', `${child.value}\n`), attr('stdin', stdin)],
            children: [child],
          } as Node;
        } else visit(child);
      });
    };
    visit(tree);
  };
}

// Keep headings in normal flow for hash links and the table of contents.
// Body layout can wait until that entry gets near the viewport.
function rehypeReferenceEntries() {
  return (tree: Node, file: { path: string }) => {
    if (!libraryPage(file.path)) return;
    const children: Node[] = [];
    let body: Node[] | undefined;
    for (const child of tree.children ?? []) {
      if (preview && child.type === 'mdxjsEsm') {
        children.push(child);
      } else if (child.tagName === 'h3' || child.tagName === 'h4') {
        body = [];
        const entry = { type: 'element', tagName: 'div', properties: { className: ['reference-entry'] }, children: body };
        children.push(child, entry);
      } else {
        (body ?? children).push(child);
      }
    }
    // These generated Markdown pages are static in preview. Sending each
    // token and table cell through React's dev stack tracing can exhaust
    // the heap on a single module. Keep headings and the TOC in React.
    tree.children = preview ? children.map(staticLibraryBlock) : children;
  };
}

function staticLibraryBlock(node: Node): Node {
  if (node.type !== 'element' || /^h[1-6]$/.test(node.tagName ?? '')) return node;
  const html = hastToHtml(node as Parameters<typeof hastToHtml>[0]);
  return {
    type: 'mdxJsxFlowElement',
    name: 'StaticLibraryBlock',
    attributes: [{ type: 'mdxJsxAttribute', name: 'html', value: html }],
    children: [],
  } as Node;
}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: [[remarkMath, { singleDollarTextMath: false }], remarkLive, remarkRun, remarkDecisions],
    rehypePlugins: (v) => [rehypeKatex, ...v, rehypeReferenceEntries],
    rehypeCodeOptions: {
      themes: { light: 'github-light-default', dark: 'github-dark-default' },
      langs: [{ ...cpGrammar, name: 'cp', aliases: ['cplang'] }, 'cpp', 'python', 'java', 'rust', 'sh', 'json'],
    },
  },
});
