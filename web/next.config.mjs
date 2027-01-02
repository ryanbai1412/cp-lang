import { createMDX } from 'fumadocs-mdx/next';
import { existsSync, readFileSync } from 'node:fs';

const withMDX = createMDX();
// A report from an old tab must identify the build it loaded, not the latest deployment.
const stamp = new URL('./public/version.json', import.meta.url);

const preview = process.env.NODE_ENV === 'development' && process.env.CPL_PLAY_PREVIEW === '1';
const cli = new URL('./content/generated/cli.json', import.meta.url);

/** @type {import('next').NextConfig} */
const config = {
  env: {
    NEXT_PUBLIC_PLAY_PREVIEW: preview ? '1' : '',
    NEXT_PUBLIC_CPL_VERSION: existsSync(cli) ? JSON.parse(readFileSync(cli, 'utf8')).version : '',
    NEXT_PUBLIC_SITE_COMMIT: existsSync(stamp) ? JSON.parse(readFileSync(stamp, 'utf8')).commit : 'local',
  },
  ...(preview ? {
    // The preview probes and browser suites use the IPv4 loopback address.
    allowedDevOrigins: ['127.0.0.1'],
    async rewrites() {
      return { beforeFiles: [
        { source: '/api/library/:path*/', destination: `${process.env.CPL_PLAY_ORIGIN}/api/library/:path*/` },
        { source: '/wasm/:path*', destination: `${process.env.CPL_PLAY_ORIGIN}/wasm/:path*` },
      ] };
    },
  } : { output: 'export' }),
  reactStrictMode: true,
  images: { unoptimized: true },
  trailingSlash: true,
};

export default withMDX(config);
