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
      // More-specific prefixes MUST precede shorter ones because Vite matches proxy keys in order.
      "/api/tap-proxy/gaia-ari": {
        target: "https://gaia.ari.uni-heidelberg.de",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/gaia-ari/, "/tap/sync"),
      },
      "/api/tap-proxy/gaia-aip": {
        target: "https://gaia.aip.de",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/gaia-aip/, "/tap/sync"),
      },
      "/api/tap-proxy/gaia": {
        target: "https://gea.esac.esa.int",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/gaia/, "/tap-server/tap/sync"),
      },
      "/api/tap-proxy/datalab": {
        target: "https://datalab.noirlab.edu",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/datalab/, "/tap/sync"),
      },
      "/api/tap-proxy/simbad": {
        target: "https://simbad.cds.unistra.fr",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/simbad/, "/simbad/sim-tap/sync"),
      },
      "/api/tap-proxy/vizier-cfa": {
        target: "https://vizier.cfa.harvard.edu",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier-cfa/, "/viz-bin/asu-tsv"),
      },
      "/api/tap-proxy/vizier-idia": {
        target: "https://vizier.idia.ac.za",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier-idia/, "/viz-bin/asu-tsv"),
      },
      "/api/tap-proxy/vizier-iucaa": {
        target: "https://vizier.iucaa.in",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier-iucaa/, "/viz-bin/asu-tsv"),
      },
      "/api/tap-proxy/vizier-china": {
        target: "http://vizier.china-vo.org",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier-china/, "/viz-bin/asu-tsv"),
      },
      "/api/tap-proxy/vizier-naoj": {
        target: "http://vizier.nao.ac.jp",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier-naoj/, "/viz-bin/asu-tsv"),
      },
      "/api/tap-proxy/vizier": {
        target: "http://tapvizier.cds.unistra.fr",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api\/tap-proxy\/vizier/, "/TAPVizieR/tap/sync"),
      },
    },
  },
  preview: {
    port: 4173,
    strictPort: true,
  },
});
