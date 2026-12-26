import type { Metadata } from "next";
import { EcranGuichet } from "@/features/cash/guichet";

export const metadata: Metadata = {
  title: "Encaisser un paiement",
  description: "Guichet : factures dues d'un élève, encaissement et reçu.",
};

export default function Page() {
  return <EcranGuichet />;
}
