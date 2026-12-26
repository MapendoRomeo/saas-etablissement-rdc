import type { Metadata } from "next";
import { EcranEtablissement } from "@/features/tenant/etablissement";

export const metadata: Metadata = {
  title: "Établissement",
  description: "Identité, campus et numérotations de votre établissement.",
};

export default function EtablissementPage() {
  return <EcranEtablissement />;
}
