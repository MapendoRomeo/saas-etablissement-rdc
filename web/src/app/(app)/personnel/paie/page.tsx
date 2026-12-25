import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranCycles } from "@/features/paie/cycles";

export const metadata: Metadata = {
  title: "Paie",
  description: "Cycles de paie : préparation, approbation et versement.",
};

export default function Page() {
  return (
    <Suspense>
      <EcranCycles />
    </Suspense>
  );
}
