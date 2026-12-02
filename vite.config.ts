import { resolve } from 'node:path';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig, loadEnv, type UserConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

export default ({ mode }: { mode: string }): UserConfig => {
  const env = loadEnv(mode, process.cwd(), '');
  const appType = env.VITE_APP || 'app';
  const root = resolve(import.meta.dirname, 'src', appType);
  const minify = env.NODE_ENV !== 'development';

  return defineConfig({
    plugins: [
      vue({
        template: {
          compilerOptions: {
            isCustomElement: tag => tag.startsWith('altcha-'),
          },
        },
      }),
    ],

    root,
    base: '/',
    publicDir: 'assets/public',
    envDir: resolve(import.meta.dirname),
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
    },
    build: {
      outDir: resolve(import.meta.dirname, env.VITE_BUILD_PATH || 'dist'),
      emptyOutDir: true,
      manifest: false,
      rollupOptions: {
        input: '/index.html',
        output: {
          manualChunks: id => {
            if (id.includes('hls.js')) {
              return 'hls';
            }
            if (id.includes('node_modules')) {
              return 'vendor';
            }
            if (id.includes('app/styles/ui')) {
              return 'ui';
            }
            if (id.includes('app/styles/app')) {
              return 'app';
            }
            if (id.includes('app/styles/dist')) {
              return 'dist';
            }
          },
        },
      },
      target: ['es2021', 'chrome105', 'safari13'],
      assetsInlineLimit: 4096,
      minify,
    },

    define: {
      __APP_VERSION__: JSON.stringify(getBuildDate()),
    },

    resolve: {
      alias: {
        '@app': fileURLToPath(new URL('./src/app', import.meta.url)),
        '@locales': fileURLToPath(new URL('./src/locales', import.meta.url)),
        'hls.js': 'hls.js/dist/hls.light.mjs',
      },
    },

    css: {
      preprocessorOptions: {
        scss: {
          quietDeps: true,
          silenceDeprecations: ['color-functions', 'global-builtin', 'import'],
        },
      },
    },
  });
};

function getBuildDate(): string {
  return new Date().toISOString().slice(0, 10).replace(/-/g, '');
}
