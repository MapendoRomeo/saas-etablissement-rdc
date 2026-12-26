import { defineConfig, devices } from "@playwright/test";

/* Safari n'accepte un cookie `Secure` qu'en HTTPS : façade de `scripts/e2e/tls.mjs`. */
const SAFARI = {
  baseURL: process.env.E2E_URL_TLS ?? "https://localhost:3443",
  ignoreHTTPSErrors: true,
};

/* Parcours de bout en bout contre la vraie API et l'école de démonstration.
 * La pile (base neuve, API, site construit) est lancée par
 * `scripts/e2e/pile.sh`, en local comme en CI. */
export default defineConfig({
  testDir: "./tests/e2e",
  outputDir: "./test-results",
  timeout: 60_000,
  expect: { timeout: 15_000 },
  // Une seule base partagée : les parcours se suivent, dans l'ordre des fichiers.
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  reporter: process.env.CI
    ? [["github"], ["html", { open: "never" }]]
    : [["list"]],
  use: {
    baseURL: process.env.E2E_URL ?? "http://localhost:3100",
    locale: "fr-FR",
    timezoneId: "Africa/Kinshasa",
    // Un bouton introuvable se dit tout de suite, pas à la fin du parcours.
    actionTimeout: 15_000,
    navigationTimeout: 30_000,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    {
      name: "ordinateur",
      testIgnore: /telephone|navigateurs/,
      use: { ...devices["Desktop Chrome"], viewport: { width: 1366, height: 768 } },
    },
    {
      name: "telephone",
      testMatch: /telephone/,
      use: { ...devices["Pixel 7"] },
    },
    // Lancés à part (`--project`) : ils demandent leurs propres navigateurs.
    {
      name: "firefox",
      testMatch: /navigateurs/,
      use: { ...devices["Desktop Firefox"], viewport: { width: 1366, height: 768 } },
    },
    {
      name: "safari",
      testMatch: /navigateurs/,
      use: { ...devices["Desktop Safari"], viewport: { width: 1366, height: 768 }, ...SAFARI },
    },
    {
      name: "iphone",
      testMatch: /navigateurs/,
      use: { ...devices["iPhone 13"], ...SAFARI },
    },
  ],
});
