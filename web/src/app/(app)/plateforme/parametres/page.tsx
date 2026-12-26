import type { Metadata } from "next";
import { EcranReglages } from "@/features/plateforme/reglages";

export const metadata: Metadata = {
  title: "Paramètres de la plateforme",
  description: "Identité de l'éditeur, délais proposés et durée du support.",
};

export default function Page() {
  return <EcranReglages />;
}
