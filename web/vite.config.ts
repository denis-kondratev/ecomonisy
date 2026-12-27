import { defineConfig } from "vitest/config";

export default defineConfig({
  // Настройки мира лежат рядом с web/, в configs/.
  server: { fs: { allow: [".."] } },
  // Тесты проживают по несколько лет мира, на медленной машине это дольше обычных 5 секунд.
  test: { testTimeout: 60_000 },
});
