import type { Metadata } from "next";
import { EcranStructure } from "@/features/academic/structure";

/* Niveaux, cycles, grades et sections (US-06-04, US-06-05). */

export const metadata: Metadata = {
  title: "Structure pédagogique",
  description:
    "Définissez les niveaux, cycles, grades et sections de votre établissement.",
};

export default function StructurePage() {
  return <EcranStructure />;
}
