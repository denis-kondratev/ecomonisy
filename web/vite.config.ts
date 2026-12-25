import { defineConfig } from "vite";

export default defineConfig({
  // Настройки мира лежат рядом с web/, в configs/.
  server: { fs: { allow: [".."] } },
});
