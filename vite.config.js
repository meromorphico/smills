import fs from "node:fs";
import path from "node:path";
import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";


const host = process.env.TAURI_DEV_HOST;

function smillsOrtDevAndPrunePlugin() {
  const ortDistDir = path.resolve("node_modules/onnxruntime-web/dist");

  const ortFiles = {
    "/ort/ort-wasm-simd-threaded.asyncify.wasm": {
      file: "ort-wasm-simd-threaded.asyncify.wasm",
      mime: "application/wasm",
    },
    "/ort/ort-wasm-simd-threaded.asyncify.mjs": {
      file: "ort-wasm-simd-threaded.asyncify.mjs",
      mime: "text/javascript; charset=utf-8",
    },
  };

  return {
    name: "smills-ort-dev-and-prune",

    configureServer(server) {

      const ortMiddleware = (req, res, next) => {
        const cleanUrl = (req.url || "").split("?")[0];
        const hit = ortFiles[cleanUrl];
        if (!hit) return next();
        const fullPath = path.join(ortDistDir, hit.file);
        if (!fs.existsSync(fullPath)) return next();
        res.statusCode = 200;
        res.setHeader("Content-Type", hit.mime);
        res.setHeader("Cross-Origin-Resource-Policy", "cross-origin");
        res.setHeader("Access-Control-Allow-Origin", "*");
        fs.createReadStream(fullPath).pipe(res);
      };
      server.middlewares.use(ortMiddleware);
    },

    generateBundle(_options, bundle) {
      const names = Object.keys(bundle);
      for (const name of names) {
        const base = path.basename(name);
        if (/^ort-wasm.*\.(wasm|mjs)$/i.test(base)) {
          delete bundle[name];
          continue;
        }
        if (/\.(ttf|woff)$/i.test(base)) {
          const woff2Candidate = name.replace(/\.(ttf|woff)$/i, ".woff2");
          if (bundle[woff2Candidate] || /^KaTeX_|^nunito/i.test(base)) {
            delete bundle[name];
          }
        }
      }
    },
  };
}


export default defineConfig(async () => ({
  plugins: [tailwindcss(), sveltekit(), smillsOrtDevAndPrunePlugin()],
  worker: {
    format:  ("es"),
  },


  clearScreen: false,

  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    headers: {
      "Cross-Origin-Opener-Policy": "same-origin",
      "Cross-Origin-Embedder-Policy": "credentialless",
    },
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {

      ignored: ["**/src-tauri/**", "**/installer/**", "**/build/**", "**/static/ort/**"],
    },
  },
}));
