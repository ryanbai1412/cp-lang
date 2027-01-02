import type { DocsLayoutProps } from "fumadocs-ui/layouts/notebook";
import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import type { ReactNode } from "react";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { DocsHeader, HomeHeader } from "@/components/site-header";
import { navLinks, site } from "./site";

function baseOptions(): BaseLayoutProps {
  return { githubUrl: site.github, links: navLinks };
}

// Both layouts render components/site-header.tsx, so every page has the same
// header. Docs and Learn keep the links in their sidebar for phones.
export function SiteLayout({ children }: { children: ReactNode }) {
  return <HomeLayout {...baseOptions()} slots={{ header: HomeHeader }}>{children}</HomeLayout>;
}

export const notebookOptions = (): Omit<DocsLayoutProps, "tree"> => ({
  ...baseOptions(),
  nav: { mode: "top" },
  links: navLinks.map((l) => ({ ...l, on: "menu" as const })),
  slots: { header: DocsHeader },
});
