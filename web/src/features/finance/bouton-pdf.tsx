"use client";

/** Bouton qui prépare puis enregistre un PDF, et dit pourquoi s'il n'y arrive pas. */

import * as React from "react";
import { toast } from "sonner";
import { Button, type ButtonProps } from "@/components/ui/button";
import { telecharger } from "@/lib/api/client";

export function BoutonPdf({
  chemin,
  nom,
  echec,
  ...bouton
}: ButtonProps & { chemin: string; nom: string; echec: string }) {
  const [enCours, setEnCours] = React.useState(false);
  async function ouvrir() {
    setEnCours(true);
    const resultat = await telecharger(chemin, nom);
    setEnCours(false);
    if (!resultat.ok) toast.error(echec, { description: resultat.message });
  }
  return (
    <Button loading={enCours} onClick={() => void ouvrir()} {...bouton} />
  );
}
