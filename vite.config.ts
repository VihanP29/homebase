import react from '@vitejs/plugin-react'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [react()],
  server: { host: '127.0.0.1', port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/.claude/**'] } },
  build: {
    target: 'safari16.4',
    // React and TanStack Query change rarely; keeping them in their own chunk
    // keeps the app entry under the 500 kB warning as workspaces grow.
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [{ name: 'vendor', test: /node_modules[\\/](react|react-dom|scheduler|@tanstack)[\\/]/ }],
        },
      },
    },
  },
  // Agent worktrees live under .claude/; never collect their tests here.
  test: { exclude: [...configDefaults.exclude, '.claude/**'] },
})
