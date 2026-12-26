"use client";

import * as React from "react";
import { ErrorState } from "@/components/patterns/error-state";
import { EnteteEtape } from "@/features/auth/cadre";
import { EnCours } from "@/features/auth/en-cours";
import { Issue, type IssueFinale } from "@/features/auth/issue";
import { appelApi } from "@/lib/api/client";
import { formatLongDate } from "@/lib/format";
import { pourcentage } from "./format";
import type { BulletinVerifie } from "./types";

/**
 * Un bulletin imprimé est-il authentique (UX-RCP-03) ? La page donne de quoi comparer
 * le papier à l'original, et rien de plus : ni nom, ni notes.
 */

export const ROUTE_VERIFICATION = "/api/report-card-verifications";

const ISSUES: Record<BulletinVerifie["status"], IssueFinale> = {
  authentic: {
    ton: "succes",
    titre: "Ce bulletin est authentique.",
    description:
      "L'école l'a publié. Comparez ces lignes à celles du papier : elles doivent être les mêmes.",
  },
  amended: {
    ton: "erreur",
    titre: "Ce bulletin a été remplacé.",
    description:
      "L'école l'avait publié, puis l'a corrigé par un avenant. Demandez la nouvelle version à la famille ou à l'école.",
  },
};

const INCONNU: IssueFinale = {
  ton: "erreur",
  titre: "Ce bulletin est inconnu.",
  description:
    "Aucun bulletin publié ne porte ce code. Vérifiez l'adresse, ou demandez à l'école de confirmer le document.",
};

type Etat =
  | { phase: "lecture" }
  | { phase: "lue"; bulletin: BulletinVerifie }
  | { phase: "inconnu" }
  | { phase: "refus"; message: string; requestId?: string };

function Repere({
  libelle,
  children,
}: {
  libelle: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-0.5 border-b border-separateur py-3 last:border-b-0">
      <dt className="text-small text-texte-2">{libelle}</dt>
      <dd className="text-body font-medium break-words text-texte-1">
        {children}
      </dd>
    </div>
  );
}

export function VerificationBulletin({ code }: { code: string }) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "lecture" });
  const lire = React.useCallback(async (): Promise<Etat> => {
    const resultat = await appelApi<BulletinVerifie>(
      "GET",
      `${ROUTE_VERIFICATION}/${encodeURIComponent(code)}`,
    );
    if (resultat.ok) return { phase: "lue", bulletin: resultat.donnees };
    // Une panne n'est pas un faux : seul ce code dit que le bulletin est inconnu.
    if (resultat.code === "REPORT_CARD_UNKNOWN") return { phase: "inconnu" };
    return {
      phase: "refus",
      message: resultat.message,
      requestId: resultat.requestId,
    };
  }, [code]);
  React.useEffect(() => {
    let affichee = true;
    void lire().then((lu) => {
      if (affichee) setEtat(lu);
    });
    return () => {
      affichee = false;
    };
  }, [lire]);

  if (etat.phase === "lecture") {
    return (
      <div className="flex flex-col gap-8">
        <EnteteEtape titre="Vérifier un bulletin" />
        <EnCours>Vérification en cours…</EnCours>
      </div>
    );
  }
  if (etat.phase === "refus") {
    return (
      <ErrorState
        title="Le bulletin n'a pas pu être vérifié."
        description={etat.message}
        requestId={etat.requestId}
        onRetry={() => {
          setEtat({ phase: "lecture" });
          void lire().then(setEtat);
        }}
      />
    );
  }
  if (etat.phase === "inconnu") return <Issue issue={INCONNU} />;
  const { bulletin } = etat;
  return (
    <Issue issue={ISSUES[bulletin.status]}>
      <dl className="flex flex-col">
        <Repere libelle="École">{bulletin.school}</Repere>
        <Repere libelle="Élève (initiales)">{bulletin.student_initials}</Repere>
        <Repere libelle="Classe">{bulletin.class}</Repere>
        <Repere libelle="Période">
          {bulletin.period}, {bulletin.year}
        </Repere>
        <Repere libelle="Pourcentage">
          {pourcentage(bulletin.percentage)}
        </Repere>
        <Repere libelle="Numéro">{bulletin.number}</Repere>
        <Repere libelle="Édité le">{formatLongDate(bulletin.issued_on)}</Repere>
      </dl>
    </Issue>
  );
}
