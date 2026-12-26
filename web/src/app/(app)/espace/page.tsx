import type { Metadata } from "next";
import { Accueil } from "@/features/reporting/accueil";

/* Accueil de l'établissement courant (US-02-04, US-17-01) : porte d'entrée
 * après connexion ou sélection, adaptée au rôle par l'API. */

export const metadata: Metadata = {
  title: "Vue d'ensemble",
  description: "Ce qui attend votre action et les chiffres du jour.",
};

export default function EspacePage() {
  return <Accueil />;
}
