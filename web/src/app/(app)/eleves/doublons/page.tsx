import type { Metadata } from "next";
import { EcranDoublons } from "@/features/eleves/ecran-doublons";

/* Doublons possibles : deux fiches pour un même élève (FR-STD-003, UX-STD-07). */

export const metadata: Metadata = {
  title: "Doublons possibles",
  description: "Comparez les fiches d'élèves qui se ressemblent.",
};

export default function DoublonsPage() {
  return <EcranDoublons />;
}
