import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';
import { devProxy } from '../../packages/web-dev/src/vite-proxy';

// Development only: the guarded proxy that adds the dev token to `/v1` (or, with MELDFRAME_WEB_SIGNIN=1, passes a person's cookies) lives in packages/web-dev (its header says what to set).
const wasmGlue = existsSync(new URL('./.wasm/meldframe_wasm.js', import.meta.url)) ? './.wasm/meldframe_wasm.js' : './src/wasm-missing.ts';
const webPackages = Object.fromEntries(
  ['canvas', 'paint', 'input', 'assets', 'link', 'transport', 'document', 'tokens', 'chrome', 'shell', 'panels', 'variables', 'variables-io', 'activity', 'feedback', 'export', 'access'].map((p) => [`@meldframe/web-${p}`, fileURLToPath(new URL(`../../packages/web-${p}/src`, import.meta.url))]),
);
const { resolved, plugin: devGuard, proxy } = devProxy(process.env);

export default defineConfig(({ command }) => {
  // Only a running server (dev or preview) refuses a bad target or token; `vite build` and the tests do not need them.
  if (command === 'serve' && !process.env.VITEST) {
    if (resolved.error) throw new Error(resolved.error);
    if (resolved.warning) console.warn(`warning: ${resolved.warning}`);
  }
  return {
    // svelte() takes .svelte and react() takes .tsx only, so the two never see the same file.
    plugins: [svelte(), react({ include: /\.tsx$/ }), tailwindcss(), devGuard],
    // The file to open (the session names none); the actor is the session's (GET /v1/session: the server's, or the dev proxy's for a dev token).
    define: { __FILE__: JSON.stringify(process.env.MELDFRAME_WEB_FILE ?? 'file_dev') },
    resolve: {
      conditions: ['browser'],
      // The packages sit outside apps/web and have no node_modules: React and Base UI are resolved from here, as one copy.
      dedupe: ['react', 'react-dom', '@base-ui/react'],
      // The web packages (packages/web-*, each its own unit of the size check) are used as source.
      alias: {
        ...webPackages,
        'bits-ui': fileURLToPath(new URL('./node_modules/bits-ui', import.meta.url)),
        // The generated WASM glue (tools/build-wasm.sh). Without it the stub stands in, which fails with a clear
        // message when the page starts, so the build and the type check run without the wasm toolchain.
        '@meldframe/wasm': fileURLToPath(new URL(wasmGlue, import.meta.url)),
      },
    },
    // The React side loads on demand, so the dev server would find each Base UI family on its first import, bundle it and reload the page
    // ("optimized dependencies changed"), which breaks a browser script that opened the page just before. Naming them has it bundle them at start.
    // These four are the families the React copies import today (Dialog: Export and palette, Menu, Popover: the bind picker, Tooltip). A slice that
    // imports another family (`@base-ui/react/<name>`) must add it here, or the reload comes back on the first load of that panel.
    optimizeDeps: { include: ['@base-ui/react/dialog', '@base-ui/react/menu', '@base-ui/react/popover', '@base-ui/react/tooltip'] },
    server: { proxy },
    preview: { proxy },
    test: {
      include: ['src/**/*.test.{ts,tsx}', '../../packages/web-*/src/**/*.test.{ts,tsx}', '../../packages/web-*/scripts/**/*.test.mjs'],
      environment: 'node',
    },
  };
});
