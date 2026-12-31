'use client';

import { useEffect } from 'react';

// A cold load can resolve the fragment while only the loading outline is in
// the document. Retry once with the article present, never over a restored scroll.
export function ReadingAnchor() {
  useEffect(() => {
    if (!location.hash || window.scrollY !== 0) return;
    const fragment = location.hash.slice(1);
    let id: string;
    try {
      id = decodeURIComponent(fragment);
    } catch {
      return;
    }
    document.getElementById(id)?.scrollIntoView();
  }, []);
  return null;
}
