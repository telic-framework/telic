import path from 'node:path';
import { createMDX } from 'fumadocs-mdx/next';

const withMDX = createMDX();
const websiteRoot = import.meta.dirname;

/** @type {import('next').NextConfig} */
const config = {
  reactStrictMode: true,
  // Documentation is compiled from ../docs and ../examples, outside this package.
  outputFileTracingRoot: path.join(websiteRoot, '..'),
  webpack(webpackConfig) {
    // Compiled repository Markdown imports the JSX runtime; resolve it from here.
    webpackConfig.resolve.modules = [
      ...(webpackConfig.resolve.modules ?? ['node_modules']),
      path.join(websiteRoot, 'node_modules'),
    ];
    return webpackConfig;
  },
};

export default withMDX(config);
