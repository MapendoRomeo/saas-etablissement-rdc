"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  BoutonEtape,
  CLASSES_BOUTON,
  CLASSES_CHAMP,
} from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampCode } from "@/features/auth/champ-code";
import { AideCodesPerdus } from "@/features/auth/aide-codes-perdus";
import { Issue } from "@/features/auth/issue";
import { PAGE_ECOLE_FERMEE } from "@/features/donnees-ecole/types";
import { verifierMfa } from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  effacerDefiMfa,
  lireDefiMfa,
  type DefiMfaEnAttente,
} from "@/lib/auth/mfa";
import { enregistrerSelection } from "@/lib/auth/selection";
import { naviguerVers } from "@/lib/navigation";
import { cn } from "@/lib/utils";

/**
 * Vérification du second facteur à la connexion (US-02-08, UX-AUTH-04,
 * FR-AUTH-006).
 *
 * Le ticket de défi court (5 minutes) émis par la connexion est lu depuis
 * `sessionStorage` ; l'utilisateur saisit soit le code à 6 chiffres de son
 * application d'authentification, soit un code de secours à usage unique.
 * Un code invalide ou expiré est refusé avec un message générique ; un défi
 * expiré ou consommé ramène à la connexion ; une limitation de tentatives
 * (429) affiche le délai `Retry-After`. Au succès, le BFF a posé les cookies
 * `HttpOnly` de session : navigation pleine page vers l'espace (une seule
 * appartenance) ou vers le choix d'établissement (ticket court conservé).
 */

type Mode = "code" | "secours";

type Etat =
  | { phase: "initialisation" }
  | { phase: "saisie"; defi: DefiMfaEnAttente }
  | { phase: "expiree" };

type Banniere = {
  titre: string;
  description?: string;
};

export function VerificationMfa() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "initialisation" });
  const [mode, setMode] = React.useState<Mode>("code");
  const [saisie, setSaisie] = React.useState("");
  const [banniere, setBanniere] = React.useState<Banniere | null>(null);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(
    null,
  );
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const [fait, setFait] = React.useState(false);
  const enCoursRef = React.useRef(false);
  const lanceRef = React.useRef(false);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    const defi = lireDefiMfa();
    setEtat(defi ? { phase: "saisie", defi } : { phase: "expiree" });
  }, []);

  async function envoyer() {
    if (enCoursRef.current || etat.phase !== "saisie") return;
    setBanniere(null);
    setPanne(null);

    const valeur = saisie.trim();
    if (valeur === "") {
      setBanniere({
        titre:
          mode === "code"
            ? "Le code de vérification est obligatoire."
            : "Le code de secours est obligatoire.",
      });
      return;
    }
    if (mode === "code" && !/^\d{6}$/.test(valeur)) {
      setBanniere({
        titre: "Le code de vérification doit comporter 6 chiffres.",
      });
      return;
    }

    enCoursRef.current = true;
    setEnEnvoi(true);
    const { defi } = etat;

    try {
      const resultat = await verifierMfa(
        defi.mfa_ticket,
        mode === "code" ? { code: valeur } : { recovery_code: valeur },
      );

      if (resultat.ok) {
        setSaisie("");
        setFait(true);
        purgerCachesLocaux();
        if (resultat.donnees.selection_required) {
          enregistrerSelection({
            selection_ticket: resultat.donnees.selection_ticket,
            selection_expires_in: resultat.donnees.selection_expires_in,
            user_id: resultat.donnees.user_id,
            email: resultat.donnees.email,
            memberships: resultat.donnees.memberships,
          });
          naviguerVers("/connexion/etablissement");
        } else {
          naviguerVers("/espace");
        }
        // L'état reste « envoi » pendant la navigation pleine page.
        return;
      }

      if (resultat.code === "SCHOOL_CLOSED_OWNER") {
        setSaisie("");
        effacerDefiMfa();
        purgerCachesLocaux();
        naviguerVers(PAGE_ECOLE_FERMEE);
        return;
      }

      if (resultat.code === "MFA_TICKET_INVALID") {
        effacerDefiMfa();
        setEnEnvoi(false);
        setEtat({ phase: "expiree" });
        return;
      }

      if (resultat.code === "MFA_CODE_INVALID") {
        setEnEnvoi(false);
        setBanniere({
          titre: "Code de vérification invalide ou expiré.",
        });
        return;
      }

      if (resultat.code === "TOO_MANY_ATTEMPTS") {
        setEnEnvoi(false);
        const secondes = resultat.retryAfterSeconds;
        setBanniere({
          titre:
            "Trop de tentatives de vérification. Réessayez dans quelques instants.",
          description: secondes
            ? `Délai conseillé avant une nouvelle tentative : ${secondes} ${secondes > 1 ? "secondes" : "seconde"}.`
            : undefined,
        });
        return;
      }

      if (resultat.code === "VALIDATION_ERROR") {
        setEnEnvoi(false);
        setBanniere({
          titre: "Vérifiez le code saisi et réessayez.",
        });
        return;
      }

      setEnEnvoi(false);
      setPanne({ requestId: resultat.requestId });
    } finally {
      enCoursRef.current = false;
    }
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void envoyer();
  }

  function annuler() {
    effacerDefiMfa();
    naviguerVers("/connexion");
  }

  if (etat.phase === "expiree") {
    return (
      <Issue
        slot="verification-expiree"
        issue={{
          ton: "erreur",
          titre: "Votre vérification a expiré.",
          description:
            "Reconnectez-vous pour recevoir un nouveau défi de vérification.",
        }}
      >
        <Button
          className={CLASSES_BOUTON}
          onClick={() => naviguerVers("/connexion")}
        >
          Se reconnecter
        </Button>
      </Issue>
    );
  }

  const estCode = mode === "code";
  const entete = (
    <EnteteEtape titre="Vérification en deux étapes">
      {estCode
        ? "Saisissez le code généré par votre application d'authentification."
        : "Chaque code de secours ne peut être utilisé qu'une seule fois."}
    </EnteteEtape>
  );

  if (etat.phase === "initialisation") {
    return (
      <div className="flex flex-col gap-8">
        {entete}
        <p role="status" className="text-small text-texte-2">
          Chargement de la vérification…
        </p>
      </div>
    );
  }

  function changerSaisie(valeur: string) {
    setSaisie(valeur);
    if (banniere) setBanniere(null);
  }

  return (
    <div className="flex flex-col gap-8">
      {entete}

      <form noValidate onSubmit={soumettre} className="flex flex-col gap-5">
        <p className="text-small break-words text-texte-2">
          Compte :{" "}
          <span className="font-semibold text-texte-1">{etat.defi.email}</span>
        </p>

        {panne ? (
          <ErrorState
            description="Réessayez. Si le problème persiste, communiquez la référence suivante à votre support."
            requestId={panne.requestId}
            onRetry={() => {
              setPanne(null);
              void envoyer();
            }}
          />
        ) : null}

        {banniere ? (
          <Alerte ton="danger" titre={banniere.titre}>
            {banniere.description}
          </Alerte>
        ) : null}

        {estCode ? (
          <ChampCode
            id="code-mfa"
            valeur={saisie}
            onChange={changerSaisie}
            disabled={enEnvoi}
          />
        ) : (
          <FormField id="code-secours" label="Code de secours" required>
            {(controlProps) => (
              <Input
                {...controlProps}
                type="text"
                name="code-secours"
                inputMode="text"
                autoComplete="off"
                autoCapitalize="characters"
                spellCheck={false}
                maxLength={11}
                value={saisie}
                onChange={(event) => changerSaisie(event.target.value)}
                disabled={enEnvoi}
                className={cn(CLASSES_CHAMP, "font-mono text-title")}
              />
            )}
          </FormField>
        )}

        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Vérification en cours…"
          fait={fait}
          libelleFait="Code accepté"
          className="mt-2"
        >
          Vérifier
        </BoutonEtape>

        <div className="flex flex-col items-start">
          <Button
            variant="link"
            className="min-h-11 px-0 md:min-h-11"
            onClick={() => {
              setMode(estCode ? "secours" : "code");
              setSaisie("");
              setBanniere(null);
            }}
            disabled={enEnvoi}
          >
            {estCode
              ? "Utiliser un code de secours"
              : "Utiliser un code à 6 chiffres"}
          </Button>
          <Button
            variant="link"
            className="min-h-11 px-0 text-texte-2 md:min-h-11"
            onClick={annuler}
            disabled={enEnvoi}
          >
            Annuler et revenir à la connexion
          </Button>
        </div>
        <AideCodesPerdus />
      </form>
    </div>
  );
}
