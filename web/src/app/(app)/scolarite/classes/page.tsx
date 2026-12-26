import type { Metadata } from "next";
import { EcranClasses } from "@/features/academic/classes";

/* Classes de l'année de travail (US-06-06, UX-ACD-01). */

export const metadata: Metadata = {
  title: "Classes",
  description:
    "Consultez les classes de l'année, leur effectif, leur titulaire et leurs cours.",
};

export default function ClassesPage() {
  return <EcranClasses />;
}
