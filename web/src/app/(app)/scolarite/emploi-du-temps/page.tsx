import type { Metadata } from "next";
import { EcranEmploiDuTemps } from "@/features/timetable/ecran-emploi-du-temps";

/* Emploi du temps (US-09-02, US-09-03, FR-TTB-007). */

export const metadata: Metadata = {
  title: "Emploi du temps",
  description:
    "Consultez la semaine d'une classe, d'un enseignant ou d'une salle, et préparez l'emploi du temps avant de le publier.",
};

export default function EmploiDuTempsPage() {
  return <EcranEmploiDuTemps />;
}
