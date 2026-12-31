import { createMDX } from 'fumadocs-mdx/next';
import { existsSync, readFileSync } from 'node:fs';

const withMDX = createMDX();
// A report from an old tab must identify the build it loaded, not the latest deployment.
const stamp = new URL('./public/version.json', import.meta.url);

/** @type {import('next').NextConfig} */
const config = {
  env: { NEXT_PUBLIC_SITE_COMMIT: existsSync(stamp) ? JSON.parse(readFileSync(stamp, 'utf8')).commit : 'local' },
  output: 'export',
  reactStrictMode: true,
  images: { unoptimized: true },
  trailingSlash: true,
};

export default withMDX(config);
