"use client";

import * as React from "react";

/**
 * Ouverture d'un dialogue ou d'une feuille et objet qu'il concerne. L'objet
 * reste connu pendant la fermeture animée : le titre ne change pas en route.
 */
export function useDialogue<T>() {
  const [objet, setObjet] = React.useState<T | null>(null);
  const [ouvert, setOuvert] = React.useState(false);
  return {
    objet,
    ouvert,
    ouvrir: (suivant: T) => {
      setObjet(suivant);
      setOuvert(true);
    },
    fermer: () => setOuvert(false),
  };
}
