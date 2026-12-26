import type { Metadata } from "next";
import { EcranPresences } from "@/features/attendance/ecran-presences";

/* Appels du jour, assiduité et justificatifs (US-10-01 à US-10-04). */

export const metadata: Metadata = {
  title: "Présences",
  description:
    "Faites l'appel de vos classes, suivez l'assiduité et traitez les justificatifs d'absence.",
};

export default function PresencesPage() {
  return <EcranPresences />;
}
