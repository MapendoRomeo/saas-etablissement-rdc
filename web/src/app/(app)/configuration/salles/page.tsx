import type { Metadata } from "next";
import { EcranSalles } from "@/features/timetable/ecran-salles";

/* Salles et créneaux horaires (US-09-01, FR-TTB-001, FR-ACD-013). */

export const metadata: Metadata = {
  title: "Horaires et salles",
  description:
    "Définissez les heures de cours de la semaine et les salles de l'établissement.",
};

export default function SallesPage() {
  return <EcranSalles />;
}
