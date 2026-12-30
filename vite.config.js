import { resolve } from 'node:path'
import { defineConfig, normalizePath } from 'vite'
import tailwindcss from '@tailwindcss/vite'
import config from './config.json' with { type: 'json' }

export default defineConfig({
  plugins: [tailwindcss()],
  publicDir: false,
  server: {
    host: '127.0.0.1',
    port: config.vitePort,
    strictPort: true,
    watch: {
      ignored: ['target', 'build', 'test-results', 'playwright-report'].map(dir => normalizePath(resolve(dir)) + '/**'),
    },
    cors: { origin: `http://127.0.0.1:${config.port}` },
  },
  build: {
    target: 'es2022',
    modulePreload: { polyfill: false },
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: {
        site: 'frontend/site.js',
        apps: 'frontend/apps/main.jsx',
        style: 'frontend/styles/site.css',
      },
      onwarn(warning, report) {
        // Client-only router. HTMX's optional eval path is disabled by config and CSP.
        const path = warning.id?.replaceAll('\\', '/')
        if (warning.code === 'MODULE_LEVEL_DIRECTIVE' && path?.includes('/react-router/')) return
        if (warning.code === 'EVAL' && path?.endsWith('/htmx.org/dist/htmx.esm.js')) return
        report(warning)
      },
    },
  },
})
