import { bindings, defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "fable-cloud",
    compatibilityDate: "2025-12-01",
    entrypoint: "src/index.ts",
    workersDev: true,
    env: {
      DB: bindings.d1({
        name: "fable-cloud",
        // Local-dev placeholder UUID. setup-cloudflare.sh replaces this with the
        // real D1 database UUID from `cf d1 create fable-cloud` before deploying.
        id: "85a85e4b-4065-409f-b7e9-c3e1ff561941",
      }),
      BLOBS: bindings.r2({
        name: "fable-cloud-blobs",
      }),
    },
  },
});
