import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  base: process.env.GITHUB_PAGES === "true" ? "/uvrstem/" : "/",
  plugins: [react()],
  build: { target: "es2021", sourcemap: false },
});
