"use client";

/**
 * Un enseignant ou une salle déjà pris dans un autre brouillon se confirme : le
 * premier refus nomme chaque conflit, le second envoi garde la place en
 * connaissance de cause. Changer la saisie retire l'accord donné.
 */

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { ErreurApi } from "@/lib/api/requetes";
import { compter } from "./signalements";
import type { Conflit } from "./types";

export function useConflitsAConfirmer(saisie: string) {
  const [refus, setRefus] = React.useState<{
    saisie: string;
    messages: string[];
  } | null>(null);
  const messages = refus?.saisie === saisie ? refus.messages : [];
  return {
    messages,
    confirme: messages.length > 0,
    /** Retient un refus qui se confirme ; toute autre erreur suit son cours. */
    intercepter(erreur: unknown) {
      if (erreur instanceof ErreurApi && erreur.code === "DRAFT_CONFLICT") {
        const { conflicts = [] } = (erreur.data ?? {}) as {
          conflicts?: Conflit[];
        };
        setRefus({
          saisie,
          messages:
            conflicts.length > 0
              ? conflicts.map((conflit) => conflit.message)
              : [erreur.message],
        });
        return;
      }
      throw erreur;
    },
  };
}

export function ConflitsAConfirmer({
  messages,
}: {
  messages: readonly string[];
}) {
  if (messages.length === 0) return null;
  return (
    <Alerte
      ton="attention"
      titre={`${compter(messages.length, "conflit", "conflits")} avec un autre brouillon`}
    >
      <ul className="flex flex-col gap-1">
        {messages.map((message) => (
          <li key={message}>{message}</li>
        ))}
      </ul>
      <p className="mt-1">
        La première classe publiée gardera la place ; l&apos;autre sera à
        corriger.
      </p>
    </Alerte>
  );
}
