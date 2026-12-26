import type { Metadata } from "next";
import { EcranIdentite } from "@/features/tenant/identite";

export const metadata: Metadata = {
  title: "Identité de l'établissement",
  description: "Nom, références officielles, coordonnées et monnaie.",
};

export default function IdentitePage() {
  return <EcranIdentite />;
}
