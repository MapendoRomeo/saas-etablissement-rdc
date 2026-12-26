import type { Metadata } from "next";
import { EcranSynthese } from "@/features/finance/synthese";

export const metadata: Metadata = {
  title: "Finances",
  description: "Montants à encaisser, retards, taux en vigueur et dernières opérations.",
};

export default function Page() {
  return <EcranSynthese />;
}
