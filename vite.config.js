import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [
    svelte({
      onwarn(warning, handler) {
        // The UI intentionally uses Svelte's legacy component syntax (export let / $: /
        // slots / on:click). Svelte 5 still supports it, so hide only the migration hints
        // while keeping real compiler and accessibility warnings visible.
        if (warning.code && warning.code.endsWith("_deprecated")) return;
        handler(warning);
      },
    }),
  ],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "esnext",
    chunkSizeWarningLimit: 900,
  },
});
