"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import { StepUpDialog } from "@/features/auth/step-up-dialog";
import { SessionExpiree } from "@/features/compte/etats-acces";
import { changerMotDePasse } from "@/lib/api/auth";
import { PASSWORD_RULES_HELP, validatePassword } from "@/lib/password-policy";

type Erreurs = { actuel?: string; nouveau?: string };

type Echec =
  | { genre: "attente"; secondes?: number }
  | { genre: "expiree" }
  | { genre: "panne"; requestId?: string };

const IDENTIQUE = "Choisissez un mot de passe différent de l'actuel.";

function phraseAppareils(nombre: number): string {
  if (nombre === 0) return "Aucun autre appareil n'était connecté.";
  return nombre > 1
    ? `Vos ${nombre} autres appareils sont déconnectés.`
    : "Votre autre appareil est déconnecté.";
}

function phraseAttente(secondes?: number): string {
  return secondes
    ? `Réessayez dans ${secondes} ${secondes > 1 ? "secondes" : "seconde"}.`
    : "Réessayez dans quelques instants.";
}

/** Vidé dès qu'il se ferme : aucun mot de passe ne reste en mémoire. */
function FormulaireMotDePasse({
  surFait,
  surAnnulation,
}: {
  surFait: (appareilsDeconnectes: number) => void;
  surAnnulation: () => void;
}) {
  const [actuel, setActuel] = React.useState("");
  const [nouveau, setNouveau] = React.useState("");
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [echec, setEchec] = React.useState<Echec | null>(null);
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const [aConfirmer, setAConfirmer] = React.useState(false);
  // Un envoi est resté sans réponse : le mot de passe a peut-être déjà changé.
  const sansReponseRef = React.useRef(false);

  async function envoyer() {
    if (enEnvoi) return;
    setEchec(null);
    const saisie: Erreurs = {};
    if (actuel === "") saisie.actuel = "Indiquez votre mot de passe actuel.";
    const violations = validatePassword(nouveau);
    if (violations.length > 0) saisie.nouveau = violations.join(" ");
    else if (nouveau === actuel) saisie.nouveau = IDENTIQUE;
    setErreurs(saisie);
    if (saisie.actuel || saisie.nouveau) return;

    setEnEnvoi(true);
    const resultat = await changerMotDePasse(actuel, nouveau);
    setEnEnvoi(false);
    if (resultat.ok) {
      surFait(resultat.sessionsRevoked);
      return;
    }
    switch (resultat.code) {
      case "STEP_UP_REQUIRED":
        setAConfirmer(true);
        return;
      case "CURRENT_PASSWORD_INVALID":
        setErreurs({
          actuel: sansReponseRef.current
            ? "Il a sans doute déjà changé : reconnectez-vous avec le nouveau."
            : "Ce n'est pas votre mot de passe actuel.",
        });
        return;
      case "PASSWORD_UNCHANGED":
        setErreurs({ nouveau: IDENTIQUE });
        return;
      case "PASSWORD_POLICY_VIOLATION":
        setErreurs({
          nouveau: resultat.details.join(" ") || PASSWORD_RULES_HELP,
        });
        return;
      case "TOO_MANY_ATTEMPTS":
      case "TOO_MANY_REQUESTS":
        setEchec({ genre: "attente", secondes: resultat.retryAfterSeconds });
        return;
      case "SESSION_INVALID":
        setEchec({ genre: "expiree" });
        return;
      default:
        sansReponseRef.current = true;
        setEchec({ genre: "panne", requestId: resultat.requestId });
    }
  }

  if (echec?.genre === "expiree") {
    return (
      <SessionExpiree>
        Reconnectez-vous pour changer votre mot de passe.
      </SessionExpiree>
    );
  }
  return (
    <>
      <form
        noValidate
        onSubmit={(evenement) => {
          evenement.preventDefault();
          void envoyer();
        }}
        className="flex flex-col gap-5"
      >
        {echec?.genre === "panne" ? (
          <ErrorState
            description="Réessayez. Si le problème persiste, communiquez la référence suivante à votre support."
            requestId={echec.requestId}
            onRetry={() => void envoyer()}
          />
        ) : null}
        {echec?.genre === "attente" ? (
          <Alerte ton="danger" titre="Trop d'essais.">
            {phraseAttente(echec.secondes)}
          </Alerte>
        ) : null}
        <ChampMotDePasse
          id="mot-de-passe-actuel"
          label="Mot de passe actuel"
          autoComplete="current-password"
          valeur={actuel}
          erreur={erreurs.actuel}
          disabled={enEnvoi}
          onChange={(valeur) => {
            setActuel(valeur);
            setErreurs(({ nouveau: autre }) => ({ nouveau: autre }));
          }}
        />
        <ChampMotDePasse
          id="nouveau-mot-de-passe"
          label="Nouveau mot de passe"
          autoComplete="new-password"
          avecForce
          aide={PASSWORD_RULES_HELP}
          valeur={nouveau}
          erreur={erreurs.nouveau}
          disabled={enEnvoi}
          onChange={(valeur) => {
            setNouveau(valeur);
            setErreurs(({ actuel: autre }) => ({ actuel: autre }));
          }}
        />
        <div className="flex flex-wrap gap-3">
          <Button type="submit" loading={enEnvoi} loadingText="Changement…">
            Changer mon mot de passe
          </Button>
          <Button
            type="button"
            variant="secondary"
            disabled={enEnvoi}
            onClick={surAnnulation}
          >
            Annuler
          </Button>
        </div>
      </form>
      <StepUpDialog
        open={aConfirmer}
        onOpenChange={setAConfirmer}
        action="password.change"
        description="Votre compte a un second facteur : donnez aussi un code."
        codeSeul
        onVerified={() => void envoyer()}
      />
    </>
  );
}

/**
 * Changer son mot de passe depuis « Mon compte » (FR-AUTH-005) : l'actuel, le
 * nouveau, et un code si le compte a un second facteur. Les autres appareils sont
 * déconnectés, celui-ci continue.
 */
export function MotDePasse({ surChangement }: { surChangement: () => void }) {
  const [ouvert, setOuvert] = React.useState(false);
  const [deconnectes, setDeconnectes] = React.useState<number | null>(null);
  return (
    <SectionPage
      titre="Mot de passe"
      aide="Changez-le dès que quelqu'un d'autre a pu le voir."
    >
      {deconnectes !== null ? (
        <Alerte ton="succes" titre="Votre mot de passe est changé.">
          {phraseAppareils(deconnectes)}
        </Alerte>
      ) : null}
      <Button
        type="button"
        variant="secondary"
        className="self-start"
        onClick={() => {
          setDeconnectes(null);
          setOuvert(true);
        }}
      >
        Changer mon mot de passe
      </Button>
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent
          titre="Changer mon mot de passe"
          description="Vos autres appareils seront déconnectés. Celui-ci reste ouvert."
        >
          <FormulaireMotDePasse
            surFait={(nombre) => {
              setOuvert(false);
              setDeconnectes(nombre);
              surChangement();
            }}
            surAnnulation={() => setOuvert(false)}
          />
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
