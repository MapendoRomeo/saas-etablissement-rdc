import type { Metadata } from "next";
import { EcranFacturation } from "@/features/finance/facturation";

export const metadata: Metadata = {
  title: "Facturer des frais",
  description: "Facturez une classe, un grade ou un élève après un aperçu.",
};

export default function Page() {
  return <EcranFacturation />;
}
