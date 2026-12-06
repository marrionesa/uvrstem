import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed port during dev; fail instead of picking a random one.
export default defineConfig({
  base: process.env.GITHUB_PAGES === "true" ? "/uvrstem/app/" : "/",
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: false,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "es2021",
    minify: "esbuild",
    sourcemap: false,
  },
});
