import type { Metadata } from "next";
import { EcranFactures } from "@/features/finance/liste-factures";

export const metadata: Metadata = {
  title: "Factures",
  description: "Factures de frais scolaires et soldes par élève.",
};

export default function Page() {
  return <EcranFactures />;
}
