import { configDefaults, defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  resolve: {
    tsconfigPaths: true,
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./tests/setup.ts"],
    include: ["tests/**/*.test.{ts,tsx}", "src/**/*.test.{ts,tsx}"],
    // Bout en bout : lancés par Playwright (`npm run test:e2e`).
    exclude: [...configDefaults.exclude, "tests/e2e/**"],
    // Les tests d'interface (Radix + saisie caractère par caractère) approchent
    // la limite par défaut de 5 s quand plusieurs fichiers tournent en parallèle.
    testTimeout: 15_000,
  },
});
