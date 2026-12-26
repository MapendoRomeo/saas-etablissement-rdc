import type { Metadata } from "next";
import { EcranConduite } from "@/features/reportcard/conduite";

/* Conduite et application d'une classe, saisies par son titulaire. */

export const metadata: Metadata = {
  title: "Conduite et application",
  description: "La conduite et l'application de chaque élève d'une classe.",
};

export default function ConduitePage() {
  return <EcranConduite />;
}
