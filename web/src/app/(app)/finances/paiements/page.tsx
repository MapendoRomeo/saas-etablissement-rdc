import type { Metadata } from "next";
import { EcranPaiements } from "@/features/cash/journal";

export const metadata: Metadata = {
  title: "Paiements",
  description: "Journal des encaissements et suivi des remboursements.",
};

export default function Page() {
  return <EcranPaiements />;
}
