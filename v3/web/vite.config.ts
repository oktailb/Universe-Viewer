import { defineConfig } from "vite";

export default defineConfig({
  base: process.env.BASE_PATH ?? "/",
  worker: {
    format: "es",
  },
  optimizeDeps: {
    exclude: ["./src/wasm/uv_wasm.js"],
  },
  server: {
    port: 5173,
    strictPort: true,
    warmup: {
      clientFiles: ["./src/main.ts", "./src/wasmWorker.ts"],
    },
    fs: {
      allow: [".."],
    },
    proxy: {
      "/api/tap-proxy/gaia": {
        target: "https://gea.esac.esa.int",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/gaia/, "/tap-server/tap/sync"),
      },
    },
  },
  preview: {
    port: 4173,
    strictPort: true,
  },
});
