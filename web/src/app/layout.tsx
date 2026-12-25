import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import type { ReactNode } from "react";
import { SCRIPT_APPARENCE } from "@/lib/session/apparence";
import "./globals.css";

/* Figtree (OFL), 20 Ko : la plus étroite des polices comparées pour les noms
 * longs, avec des chiffres alignés dans les tableaux. */
const police = localFont({
  src: "./polices/figtree-latin.woff2",
  weight: "300 900",
  display: "swap",
  variable: "--police",
});

export const metadata: Metadata = {
  title: {
    default: "Gestion d'établissement scolaire",
    template: "%s · Gestion d'établissement scolaire",
  },
  description:
    "Plateforme de gestion d'établissements scolaires en République démocratique du Congo : scolarité, évaluation et bulletins, finances et paie.",
  // Écrans de travail privés : rien à indexer.
  robots: { index: false, follow: false },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#cfe6ea" },
    { media: "(prefers-color-scheme: dark)", color: "#12323a" },
  ],
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    // Le script pose `data-theme` avant l'hydratation : écart voulu.
    <html lang="fr" className={police.variable} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: SCRIPT_APPARENCE }} />
      </head>
      <body>{children}</body>
    </html>
  );
}
