"use client";

/**
 * En-tête de l'accueil, en deux temps : le bonjour à l'encre, puis en gris ce
 * qui attend la personne. Le titre de l'écran reste un vrai titre, lu par les
 * lecteurs d'écran et rappelé dans la barre d'outils au défilement.
 */

import * as React from "react";
import { useDefinirEntete } from "@/components/shell/entete-contexte";
import { pluriel } from "@/features/reporting/affichage";
import { Precisions } from "@/features/reporting/chiffres-accueil";
import type { DonneesAccueil } from "@/features/reporting/types";
import { formatTime } from "@/lib/format";

/** Une phrase courte, tirée des seules données affichées dessous. */
export function attenteDuJour({
  view: vue,
  actions,
  day: journee,
}: DonneesAccueil): string | null {
  if (vue === "family" || vue === "basic") return null;
  if (vue === "teacher") {
    const cours = journee?.courses ?? [];
    if (cours.length === 0) return "pas de cours aujourd'hui.";
    const appels = cours.filter(({ attendance }) => attendance !== "done");
    return `${pluriel(cours.length, "cours", "cours")} aujourd'hui, ${
      appels.length === 0
        ? "tous les appels sont faits"
        : pluriel(appels.length, "appel à faire", "appels à faire")
    }.`;
  }
  const appels =
    actions.find(({ code }) => code === "attendance_missing")?.count ?? 0;
  const dossiers = actions.length - (appels > 0 ? 1 : 0);
  const phrases = [
    appels > 0
      ? pluriel(appels, "appel reste à faire", "appels restent à faire")
      : null,
    dossiers > 0
      ? pluriel(dossiers, "dossier vous attend", "dossiers vous attendent")
      : null,
  ].filter(Boolean);
  return phrases.length === 0
    ? "tout est à jour."
    : `${phrases.join(" et ")}.`;
}

export function Salutation({
  titre,
  accueil,
  contexte,
  actions,
}: {
  /** Titre de l'écran, court : « Ma journée ». */
  titre: string;
  accueil: DonneesAccueil | undefined;
  contexte: readonly (string | null | undefined)[];
  actions?: React.ReactNode;
}) {
  const ref = React.useRef<HTMLParagraphElement>(null);
  const [visible, setVisible] = React.useState(true);
  const definir = useDefinirEntete();

  React.useEffect(() => {
    definir?.({ titre, titreVisible: visible, parent: null });
  }, [definir, titre, visible]);
  React.useEffect(() => () => definir?.(null), [definir]);
  React.useEffect(() => {
    const element = ref.current;
    if (!element || typeof IntersectionObserver === "undefined") return;
    const observateur = new IntersectionObserver(
      ([entree]) => setVisible(entree?.isIntersecting ?? true),
      // La barre d'outils recouvre le haut de la zone de défilement.
      { rootMargin: "-60px 0px 0px 0px" },
    );
    observateur.observe(element);
    return () => observateur.disconnect();
  }, []);

  // L'API donne le prénom d'abord.
  const prenom = accueil?.user_name?.trim().split(/\s+/)[0];
  const soir = accueil && formatTime(accueil.generated_at) >= "18:00";
  // Un nombre reste avec son mot : « 4 appels » ne se coupe pas.
  const attente = accueil
    ? (attenteDuJour(accueil)?.replace(/(\d) /g, "$1\u00a0") ?? null)
    : null;
  const precisions = contexte.filter((texte): texte is string => Boolean(texte));
  return (
    <header className="flex flex-wrap items-start justify-between gap-x-8 gap-y-5">
      <div className="flex min-w-0 flex-1 basis-80 flex-col gap-3">
        <h1 className="sr-only">{titre}</h1>
        <p
          ref={ref}
          className="max-w-4xl text-heading font-semibold text-balance break-words text-texte-1 md:text-display"
        >
          {soir ? "Bonsoir" : "Bonjour"}
          {prenom ? ` ${prenom}` : ""}
          {attente ? (
            <>
              ,{" "}
              <span className="font-medium text-texte-3">{attente}</span>
            </>
          ) : null}
        </p>
        <div className="min-h-5 text-small text-texte-2">
          <Precisions elements={precisions} />
        </div>
      </div>
      {actions ? <div className="shrink-0 md:pt-1">{actions}</div> : null}
    </header>
  );
}
