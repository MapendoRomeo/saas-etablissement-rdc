import type { Metadata } from "next";
import { EcranEvaluations } from "@/features/assessment/evaluations";

/* Évaluations par cours et période (US-11-02, UX-GRD-01). */

export const metadata: Metadata = {
  title: "Évaluations",
  description:
    "Créez les évaluations de vos cours et suivez la saisie de leurs notes.",
};

export default function EvaluationsPage() {
  return <EcranEvaluations />;
}
