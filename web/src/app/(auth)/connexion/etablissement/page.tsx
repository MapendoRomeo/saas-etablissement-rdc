import type { Metadata } from "next";
import { EtablissementSelector } from "@/features/auth/etablissement-selector";

/* Choix ou bascule d'établissement (US-02-04, UX-AUTH-02). */

export const metadata: Metadata = {
  title: "Choisir un établissement",
  description:
    "Choisissez l'établissement dans lequel vous souhaitez travailler.",
};

export default function ChoixEtablissementPage() {
  return <EtablissementSelector />;
}
