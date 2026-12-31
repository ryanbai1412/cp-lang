"use client";

import { Check, Download } from "lucide-react";
import Link from "next/link";
import { type ReactNode, useEffect, useState } from "react";
import { Badge } from "@/components/ui/badge";
import published from "@/generated/downloads.json";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import facts from "@/lib/facts.json";
import { cn } from "@/lib/utils";

const key = "cpl-setup";

function Code({ children }: { children: string }) {
  return (
    <pre tabIndex={0} className="mt-2 overflow-x-auto rounded-md border bg-muted/40 p-3 text-xs">
      {children}
    </pre>
  );
}

type Asset = { url: string; size: number } | undefined;
const downloads = published as unknown as Record<
  string,
  Record<"vscode" | "jetbrains", Asset>
>;

// One button per release channel that ships the file, from the releases' own latest.json.
function Downloads({
  asset,
  label,
}: {
  asset: "vscode" | "jetbrains";
  label: string;
}) {
  const shipped = Object.keys(downloads).filter((c) => downloads[c][asset]);
  return (
    <div className="mt-2 flex flex-wrap gap-2">
      {shipped.map((c) => {
        const file = downloads[c][asset]!;
        return (
          <a
            key={c}
            href={file.url}
            className="inline-flex items-center gap-1.5 rounded-md border bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground hover:opacity-90"
          >
            <Download className="size-3.5" />
            {label} ({c}, {Math.round(file.size / 1024)} KB)
          </a>
        );
      })}
    </div>
  );
}

function Soon() {
  return (
    <Badge variant="outline" className="ml-2 align-middle text-[10px]">
      not published yet
    </Badge>
  );
}

const editors: { id: string; name: string; body: ReactNode }[] = [
  {
    id: "vscode",
    name: "VS Code",
    body: (
      <>
        <p>
          Download the extension, then in VS Code (or Cursor, Windsurf,
          VSCodium) open Extensions → ⋯ → Install from VSIX… and pick the file.
          Marketplace and Open VSX installs <Soon />.
        </p>
        <p className="mt-3">
          In a folder VS Code hasn&apos;t been told to trust (Restricted Mode),
          a <code>.cp</code> file is highlighted but gets no diagnostics,
          completion or runs: trust the folder and the server starts.
        </p>
        <Downloads asset="vscode" label="Download cp-lang.vsix" />
        <p className="mt-3">
          Or from a terminal (on Windows, the same two lines in PowerShell):
        </p>
        <Code>
          {
            "curl.exe -fLO https://github.com/ryanbai1412/cp-lang/releases/download/edge/cp-lang.vsix\ncode --install-extension cp-lang.vsix"
          }
        </Code>
      </>
    ),
  },
  {
    id: "neovim",
    name: "Neovim",
    body: (
      <>
        <p>
          Neovim 0.10 or later (Ubuntu 22.04&apos;s apt has 0.6: take the
          AppImage or tarball from{" "}
          <a href="https://github.com/neovim/neovim/releases">
            Neovim&apos;s releases
          </a>
          ). One command installs the plugin as a package, with nothing to add
          to your config: every <code>.cp</code> buffer gets highlighting and{" "}
          <code>cpl lsp</code> (diagnostics, completion, hover, go to definition
          with <code>vim.lsp.buf.definition()</code>, formatting with{" "}
          <code>vim.lsp.buf.format()</code>).
        </p>
        <p className="mt-3">Linux and macOS:</p>
        <Code>
          {
            "mkdir -p ~/.local/share/nvim/site/pack/cpl/start\ncurl -fsSL https://github.com/ryanbai1412/cp-lang/releases/download/edge/editors.tar.gz |\n  tar -xzf - --strip-components=1 -C ~/.local/share/nvim/site/pack/cpl/start cp-lang-editors/neovim"
          }
        </Code>
        <p className="mt-3">Windows (PowerShell):</p>
        <Code>
          {
            '$d = "$env:LOCALAPPDATA\\nvim-data\\site\\pack\\cpl\\start"; mkdir -Force $d\ncurl.exe -fsSLo "$env:TEMP\\cpl-editors.tar.gz" https://github.com/ryanbai1412/cp-lang/releases/download/edge/editors.tar.gz\ntar -xzf "$env:TEMP\\cpl-editors.tar.gz" --strip-components=1 -C $d cp-lang-editors/neovim'
          }
        </Code>
        <p className="mt-3">
          Run it again to update. With lazy.nvim, point a spec at the same
          folder instead.
        </p>
      </>
    ),
  },
  {
    id: "vim",
    name: "Vim",
    body: (
      <>
        <p>
          That gives Vim 8.2 or later the filetype, highlighting and indent,
          and installs{" "}
          <a
            className="underline"
            href="https://github.com/prabirshrestha/vim-lsp"
          >
            vim-lsp
          </a>{" "}
          beside it, through which <code>cpl lsp</code> gives live
          diagnostics, completion, hover and go to definition. If vim-lsp or
          yegappan/lsp is already installed, it uses that one instead. Without
          any LSP client, <code>:make</code> runs <code>cpl check</code> and
          puts each error in the quickfix list (<code>:copen</code>), and{" "}
          <code>gq</code> formats through <code>cpl fmt</code>. On Windows,
          use <code>~/vimfiles</code> for <code>~/.vim</code>.
        </p>
        <p className="mt-3">To install it:</p>
        <Code>
          {
            "mkdir -p ~/.vim/pack/cpl/start\ncurl -fsSL https://github.com/ryanbai1412/cp-lang/releases/download/edge/editors.tar.gz |\n  tar -xzf - --strip-components=1 -C ~/.vim/pack/cpl/start cp-lang-editors/neovim\ngit clone https://github.com/prabirshrestha/vim-lsp ~/.vim/pack/cpl/start/vim-lsp"
          }
        </Code>
      </>
    ),
  },
  {
    id: "helix",
    name: "Helix",
    body: (
      <>
        <p>
          Append <code>editors/helix/languages.toml</code> to{" "}
          <code>~/.config/helix/languages.toml</code>, then:
        </p>
        <Code>
          {
            "mkdir -p ~/.config/helix/runtime/queries\nln -s /path/to/cp-lang/editors/helix/runtime/queries/cp ~/.config/helix/runtime/queries/cp\nhx --grammar build\nhx --health cp"
          }
        </Code>
      </>
    ),
  },
  {
    id: "zed",
    name: "Zed",
    body: (
      <p>
        Registry install <Soon />. Until then, run{" "}
        <code>zed: install dev extension</code> and pick{" "}
        <code>editors/zed</code> (needs Rust with the <code>wasm32-wasip1</code>{" "}
        target).
      </p>
    ),
  },
  {
    id: "emacs",
    name: "Emacs",
    body: (
      <Code>
        {
          "(add-to-list 'load-path \"/path/to/cp-lang/editors/emacs\")\n(require 'cp-mode)\n(add-hook 'cp-mode-hook #'eglot-ensure)"
        }
      </Code>
    ),
  },
  {
    id: "jetbrains",
    name: "JetBrains",
    body: (
      <>
        <p>
          Any JetBrains IDE, 2024.3 or later. The commercial ones run{" "}
          <code>cpl lsp</code> through their own language server client; free
          IntelliJ IDEA and the Community editions run it through the LSP4IJ
          plugin, which you install from the Marketplace first.
          Marketplace install <Soon />.
        </p>
        <Downloads asset="jetbrains" label="Download cp-lang-jetbrains.zip" />
        <p className="mt-3">Or from a terminal (on Windows, in PowerShell):</p>
        <Code>
          {
            "curl.exe -fLO https://github.com/ryanbai1412/cp-lang/releases/download/edge/cp-lang-jetbrains.zip"
          }
        </Code>
        <p className="mt-3">
          Then Settings → Plugins → ⚙ → Install Plugin from Disk, pick the zip
          as it is, and restart. A <code>.cp</code> file gets diagnostics,
          completion, go to definition and formatting from <code>cpl lsp</code>;
          set the path to <code>cpl</code> under Settings → Tools → CP Lang if
          it is not on the <code>PATH</code>. Open the folder as a project:
          a file opened on its own goes to LightEdit mode, which has no
          language server, and an untrusted project opens in Safe Mode until
          you choose Trust Project.
        </p>
      </>
    ),
  },
];

const steps: { id: string; title: string; body: ReactNode }[] = [
  {
    id: "install",
    title: "Install cpl",
    body: (
      <>
        <p>
          Open{" "}
          <a href="https://github.com/ryanbai1412/cp-lang/releases">
            GitHub Releases
          </a>{" "}
          and choose the newest <code>edge-</code> prerelease with a full
          commit hash. Download the archive for your platform, verify its
          SHA-256 against <code>SHA256SUMS</code>, then extract it and add
          the directory containing <code>cpl</code> to your PATH.
        </p>
        <p className="mt-3">
          You can also build from source with a Rust toolchain.
        </p>
        <Code>{`${facts.install.clone}\n${facts.install.source}`}</Code>
        <p className="mt-3">
          Open a new terminal and run <code>cpl --version</code>. For an edge
          build, check that the suffix after <code>-edge+</code> matches the
          first 12 characters of the release commit.
        </p>
      </>
    ),
  },
  {
    id: "editor",
    title: "Install the editor extension",
    body: (
      <>
        <p>
          Every editor talks to the same language server, <code>cpl lsp</code>:
          diagnostics as you type, hover, completion, go to definition, rename
          and quick fixes.
        </p>
        <Tabs defaultValue="vscode" className="mt-3">
          <TabsList className="flex-wrap">
            {editors.map((e) => (
              <TabsTrigger key={e.id} value={e.id}>
                {e.name}
              </TabsTrigger>
            ))}
          </TabsList>
          {editors.map((e) => (
            <TabsContent
              key={e.id}
              value={e.id}
              className="text-sm text-muted-foreground"
            >
              {e.body}
            </TabsContent>
          ))}
        </Tabs>
      </>
    ),
  },
  {
    id: "verify",
    title: "Check it works",
    body: (
      <>
        <p>
          Open a <code>.cp</code> file and type <code>let x = </code>; an error
          should appear as you type. Then:
        </p>
        <Code>{"echo 'print(\"hi\")' > hi.cp\ncpl run hi.cp"}</Code>
      </>
    ),
  },
  {
    id: "loop",
    title: "Set up the contest loop",
    body: (
      <>
        <p>
          Check a solution as you write it, run it on the sample, and keep it
          formatted:
        </p>
        <Code>{"cpl check a.cp\ncpl run a.cp sample.in\ncpl fmt a.cp"}</Code>
        <p className="mt-2">
          Contest folders, saved tests, stress testing and C++ for the judge
          come back in a later release.
        </p>
      </>
    ),
  },
  {
    id: "ai",
    title: "Optional: point your AI assistant at the docs",
    body: (
      <p>
        <Link className="underline" href="/llms.txt">
          /llms.txt
        </Link>{" "}
        indexes the docs and{" "}
        <Link className="underline" href="/llms-full.txt">
          /llms-full.txt
        </Link>{" "}
        is all of them in one file, ready to paste into a rules file.
      </p>
    ),
  },
];

export function Checklist() {
  const [done, setDone] = useState<Record<string, boolean>>({});
  useEffect(() => {
    try {
      setDone(JSON.parse(localStorage.getItem(key) ?? "{}"));
    } catch {}
  }, []);
  const toggle = (id: string) => {
    const next = { ...done, [id]: !done[id] };
    setDone(next);
    localStorage.setItem(key, JSON.stringify(next));
  };
  const count = steps.filter((s) => done[s.id]).length;
  return (
    <>
      <p className="mt-4 text-sm text-muted-foreground" aria-live="polite">
        {count} of {steps.length} done
      </p>
      <ol className="mt-6 space-y-4">
        {steps.map((s, i) => (
          <li key={s.id} className="rounded-xl border p-4">
            <div className="flex items-start gap-3">
              <button
                type="button"
                onClick={() => toggle(s.id)}
                aria-pressed={!!done[s.id]}
                aria-label={`Mark "${s.title}" ${done[s.id] ? "not done" : "done"}`}
                className={cn(
                  "mt-0.5 flex size-5 shrink-0 items-center justify-center rounded border transition-colors",
                  done[s.id] &&
                    "border-primary bg-primary text-primary-foreground",
                )}
              >
                {done[s.id] && <Check className="size-3.5" />}
              </button>
              <div className="min-w-0 flex-1">
                <h2
                  className={cn(
                    "font-semibold",
                    done[s.id] && "text-muted-foreground line-through",
                  )}
                >
                  {i + 1}. {s.title}
                </h2>
                <div className="mt-1 text-sm text-muted-foreground">
                  {s.body}
                </div>
              </div>
            </div>
          </li>
        ))}
      </ol>
    </>
  );
}
