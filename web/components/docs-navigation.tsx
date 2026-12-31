'use client';

import type { DocsSlots } from 'fumadocs-ui/layouts/notebook';
import {
  Sidebar, SidebarCollapseTrigger, SidebarProvider, SidebarTrigger, useSidebar,
  type SidebarProps, type SidebarProviderProps,
} from 'fumadocs-ui/layouts/notebook/slots/sidebar';
import { createContext, useCallback, useContext, useLayoutEffect, useRef, useState } from 'react';
import { DocsHeader } from './site-header';

// Fumadocs normally wraps the article in the sidebar's media query provider.
// Switching to a drawer while the article is hydrating can discard its HTML.
// Keep that provider around the navigation only, exposing just the layout API.
type Controls = ReturnType<DocsSlots['sidebar']['useSidebar']>;
const Layout = createContext<{
  options: SidebarProviderProps;
  controls: Controls;
  connect: (controls: Controls) => void;
} | null>(null);

function useLayout() {
  const layout = useContext(Layout);
  if (!layout) throw new Error('Missing docs navigation provider');
  return layout;
}

function LayoutState({ children, ...options }: SidebarProviderProps) {
  const toggle = useRef<Controls['setOpen']>(null);
  const [controls, setControls] = useState<Controls>({
    open: false, collapsed: false, setOpen: (open) => toggle.current?.(open),
  });
  const connect = useCallback((next: Controls) => {
    toggle.current = next.setOpen;
    setControls((prev) => prev.collapsed === next.collapsed && prev.open === next.open
      ? prev : { ...prev, collapsed: next.collapsed, open: next.open });
  }, []);
  return <Layout value={{ options, controls, connect }}>{children}</Layout>;
}

function Navigation(props: SidebarProps) {
  const { collapsed, open, setOpen } = useSidebar();
  const { connect } = useLayout();
  useLayoutEffect(() => connect({ collapsed, open, setOpen }), [connect, collapsed, open, setOpen]);
  return <><DocsHeader /><Sidebar {...props} /></>;
}

export const navigationSlots = {
  sidebar: {
    provider: LayoutState,
    root: (props) => <SidebarProvider {...useLayout().options}><Navigation {...props} /></SidebarProvider>,
    trigger: SidebarTrigger,
    collapseTrigger: SidebarCollapseTrigger,
    useSidebar: () => useLayout().controls,
  },
} satisfies Partial<DocsSlots>;
