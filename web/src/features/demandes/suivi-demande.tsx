"use client";

import * as React from "react";
import Link from "next/link";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { EnCours } from "@/features/auth/en-cours";
import { Issue, type IssueFinale } from "@/features/auth/issue";
import {
  ROUTE_DEPOT,
  type StatutDemande,
  type SuiviDemande,
} from "@/features/demandes/donnees";
import { RedemanderLien } from "@/features/demandes/redemander-lien";
import { ReponseAttente } from "@/features/demandes/reponse-attente";
import { appelApi } from "@/lib/api/client";
import { formatLongDate } from "@/lib/format";

/**
 * Où en est une demande d'inscription (UX-PLT-02), par le lien secret reçu par e-mail.
 * Le jeton n'est ni affiché ni gardé, et la page ne montre rien de ce qui a été saisi.
 * En attente, on y répond ; sans le lien, on le redemande.
 */

const ISSUES: Record<StatutDemande, IssueFinale> = {
  received: {
    ton: "info",
    titre: "Votre demande est bien arrivée.",
    description: "Nous l'étudions. Notre réponse arrivera par e-mail.",
  },
  on_hold: {
    ton: "info",
    titre: "Votre demande est en attente.",
    description:
      "Lisez-en le motif, puis répondez ici : nous reprendrons aussitôt l'étude de votre demande.",
  },
  accepted: {
    ton: "succes",
    titre: "Votre école est acceptée.",
    description:
      "Un e-mail vous invite à choisir votre mot de passe. Vous pourrez vous connecter dès que votre école sera ouverte.",
  },
  refused: {
    ton: "erreur",
    titre: "Votre demande est refusée.",
    description:
      "Si votre situation change, vous pouvez déposer une nouvelle demande.",
  },
};

const REPONDUE: IssueFinale = {
  ton: "succes",
  titre: "Votre réponse est envoyée.",
  description:
    "Nous reprenons l'étude de votre demande. Notre décision arrivera par e-mail.",
};

type Etat =
  | { phase: "lecture" }
  | { phase: "lue"; suivi: SuiviDemande; repondue?: boolean }
  | { phase: "invalide" }
  | { phase: "sans_lien"; annonce?: boolean }
  | { phase: "panne"; requestId?: string };

function Repere({ libelle, children }: { libelle: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5 border-b border-separateur py-3 last:border-b-0">
      <dt className="text-small text-texte-2">{libelle}</dt>
      <dd className="text-body font-medium break-words text-texte-1">{children}</dd>
    </div>
  );
}

export function SuiviDemandeInscription({ token }: { token: string }) {
  const [etat, setEtat] = React.useState<Etat>({
    phase: token ? "lecture" : "sans_lien",
  });

  const lire = React.useCallback(async (): Promise<Etat> => {
    if (!token) return { phase: "sans_lien" };
    const resultat = await appelApi<SuiviDemande>(
      "GET",
      `${ROUTE_DEPOT}/${encodeURIComponent(token)}`,
    );
    if (resultat.ok) return { phase: "lue", suivi: resultat.donnees };
    if (resultat.statut === 404) return { phase: "invalide" };
    return { phase: "panne", requestId: resultat.requestId };
  }, [token]);
  React.useEffect(() => {
    let affichee = true;
    void lire().then((lu) => {
      if (affichee) setEtat(lu);
    });
    return () => {
      affichee = false;
    };
  }, [lire]);

  function relire() {
    setEtat({ phase: "lecture" });
    void lire().then(setEtat);
  }

  const nouvelle = (
    <Button asChild variant="secondary" className={CLASSES_BOUTON}>
      <Link href="/inscription-ecole">Déposer une nouvelle demande</Link>
    </Button>
  );

  if (etat.phase === "sans_lien") return <RedemanderLien annonce={etat.annonce} />;

  if (etat.phase === "invalide") {
    return (
      <Issue
        issue={{
          ton: "erreur",
          titre: "Ce lien de suivi n'est plus valable.",
          description:
            "Il est incomplet, ou la demande a été effacée après notre réponse.",
        }}
      >
        <Button
          className={CLASSES_BOUTON}
          onClick={() => setEtat({ phase: "sans_lien", annonce: true })}
        >
          Recevoir mon lien de suivi
        </Button>
        {nouvelle}
      </Issue>
    );
  }

  if (etat.phase === "lue") {
    const { suivi, repondue } = etat;
    return (
      <Issue
        slot="suivi-demande"
        issue={repondue ? REPONDUE : ISSUES[suivi.status]}
      >
        <dl className="pb-2">
          <Repere libelle="Référence">
            <span className="tabular">{suivi.reference}</span>
          </Repere>
          <Repere libelle="Déposée">
            le {formatLongDate(suivi.submitted_at)}
          </Repere>
          {suivi.decided_at ? (
            <Repere libelle="Notre réponse">
              le {formatLongDate(suivi.decided_at)}
            </Repere>
          ) : null}
          {suivi.reason ? (
            <Repere libelle="Motif">
              <span className="whitespace-pre-line">{suivi.reason}</span>
            </Repere>
          ) : null}
          {suivi.erased_on ? (
            <Repere
              libelle={
                suivi.status === "on_hold"
                  ? "Sans réponse, effacement de vos informations"
                  : "Effacement de vos informations"
              }
            >
              le {formatLongDate(suivi.erased_on)}
            </Repere>
          ) : null}
        </dl>
        {suivi.status === "accepted" ? (
          <Button asChild variant="secondary" className={CLASSES_BOUTON}>
            <Link href="/connexion">Aller à la connexion</Link>
          </Button>
        ) : null}
        {suivi.status === "refused" ? nouvelle : null}
        {suivi.status === "on_hold" ? (
          <ReponseAttente
            token={token}
            surReponse={(lue) =>
              setEtat({ phase: "lue", suivi: lue, repondue: true })
            }
            surChangement={relire}
          />
        ) : null}
      </Issue>
    );
  }

  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Suivre ma demande" />
      {etat.phase === "panne" ? (
        <ErrorState
          title="L'état de la demande n'a pas pu être lu."
          description="Vérifiez votre connexion, puis réessayez."
          requestId={etat.requestId}
          onRetry={relire}
        />
      ) : (
        <EnCours>Lecture de votre demande…</EnCours>
      )}
    </div>
  );
}
