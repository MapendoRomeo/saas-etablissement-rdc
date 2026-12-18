import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: {
    default: "SaaS de gestion d'établissements scolaires",
    template: "%s · SaaS de gestion d'établissements scolaires",
  },
  description:
    "Plateforme de gestion d'établissements scolaires en République démocratique du Congo : scolarité, évaluation et bulletins, finances et paie.",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="fr">
      <body>{children}</body>
    </html>
  );
}
