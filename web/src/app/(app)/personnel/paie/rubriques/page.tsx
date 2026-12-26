import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranRubriquesAvances } from "@/features/paie/configuration";

export const metadata: Metadata = {
  title: "Éléments de paie",
  description: "Primes, retenues, contributions et avances sur salaire.",
};

export default function Page() {
  return (
    <Suspense>
      <EcranRubriquesAvances />
    </Suspense>
  );
}
