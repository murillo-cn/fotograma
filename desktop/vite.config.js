import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// `/api` só existe no desenvolvimento: leva ao `fotograma-cli bridge 47990`.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420, strictPort: true,
    proxy: { "/api": { target: "http://127.0.0.1:47990", rewrite: (p) => p.slice(4), headers: { "X-Fotograma": "1" } } },
  },
  build: { target: "chrome120", outDir: "dist", emptyOutDir: true },
});
