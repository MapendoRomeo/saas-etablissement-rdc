import type { Metadata } from "next";
import { EcranSupport } from "@/features/abonnements/support";

export const metadata: Metadata = {
  title: "Accès support",
  description: "Demandes d'accès aux établissements et diagnostics.",
};

export default function Page() {
  return <EcranSupport />;
}
