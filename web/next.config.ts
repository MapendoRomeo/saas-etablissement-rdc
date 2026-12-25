import type { NextConfig } from "next";

/* La politique de contenu (CSP) dépend de l'adresse du stockage, connue au
 * démarrage et non à la compilation : elle est posée par `src/proxy.ts`. */
const entetesSecurite = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Referrer-Policy", value: "same-origin" },
  {
    key: "Permissions-Policy",
    value: "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
  },
  { key: "Strict-Transport-Security", value: "max-age=31536000" },
];

const nextConfig: NextConfig = {
  output: "standalone",
  poweredByHeader: false,
  cacheComponents: true,
  partialPrefetching: true,
  experimental: {
    // Les écrans connectés attendent la session, lue par le navigateur : ils
    // n'ont pas de contenu à prérendre. Valider segment par segment ne ferait
    // que signaler ce choix à chaque page.
    instantInsights: { validationLevel: "manual-warning" },
    // Au-delà de cette taille, Next tronque le corps sans erreur. Elle dépasse
    // donc celle du relais (10 Mio), qui répond alors un vrai `413`.
    proxyClientMaxBodySize: "11mb",
  },
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
  async headers() {
    return [{ source: "/:path*", headers: entetesSecurite }];
  },
};

export default nextConfig;
