"use client";

import * as React from "react";
import {
  telecharger,
  type EchecApi,
  type ParametresApi,
} from "@/lib/api/client";

export type FormatFichier = "xlsx" | "csv";

/** Télécharge le modèle ou les lignes annotées ; l'échec reste à afficher. */
export function useFichier(chemin: string, nom: string) {
  const [enCours, setEnCours] = React.useState(false);
  const [echec, setEchec] = React.useState<EchecApi | null>(null);
  async function charger(format: FormatFichier, parametres?: ParametresApi) {
    setEnCours(true);
    setEchec(null);
    const resultat = await telecharger(chemin, `${nom}.${format}`, {
      parametres: { ...parametres, format },
    });
    setEnCours(false);
    if (!resultat.ok) setEchec(resultat);
  }
  return { charger, enCours, echec };
}
