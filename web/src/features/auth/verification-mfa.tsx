"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { verifierMfa } from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  effacerDefiMfa,
  lireDefiMfa,
  type DefiMfaEnAttente,
} from "@/lib/auth/mfa";
import { enregistrerSelection } from "@/lib/auth/selection";
import { naviguerVers } from "@/lib/navigation";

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

function BanniereErreur({ titre, description }: Banniere) {
  return (
    <div
      role="alert"
      data-slot="erreur-verification-mfa"
      className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
    >
      <CircleAlert
        aria-hidden="true"
        className="mt-0.5 size-5 shrink-0 text-danger-600"
      />
      <div className="flex flex-1 flex-col gap-1">
        <p className="text-small font-semibold text-neutral-950">{titre}</p>
        {description ? (
          <p className="text-small text-neutral-700">{description}</p>
        ) : null}
      </div>
    </div>
  );
}

function CarteExpiree() {
  return (
    <div className="flex flex-col gap-4">
      <div
        role="alert"
        data-slot="verification-expiree"
        className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
      >
        <CircleAlert
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-danger-600"
        />
        <div className="flex flex-1 flex-col gap-1">
          <p className="text-small font-semibold text-neutral-950">
            Votre vérification a expiré.
          </p>
          <p className="text-small text-neutral-700">
            Reconnectez-vous pour recevoir un nouveau défi de vérification.
          </p>
        </div>
      </div>
      <Button
        type="button"
        className="w-full"
        onClick={() => naviguerVers("/connexion")}
      >
        Se reconnecter
      </Button>
    </div>
  );
}

export function VerificationMfa() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "initialisation" });
  const [mode, setMode] = React.useState<Mode>("code");
  const [saisie, setSaisie] = React.useState("");
  const [banniere, setBanniere] = React.useState<Banniere | null>(null);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(
    null,
  );
  const [enEnvoi, setEnEnvoi] = React.useState(false);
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

  if (etat.phase === "initialisation") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de la vérification…
      </p>
    );
  }

  if (etat.phase === "expiree") {
    return <CarteExpiree />;
  }

  const estCode = mode === "code";
  const champId = estCode ? "code-mfa" : "code-secours";

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
      <p className="text-small text-neutral-700">
        Compte :{" "}
        <span className="font-medium text-neutral-950">
          {etat.defi.email}
        </span>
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
        <BanniereErreur
          titre={banniere.titre}
          description={banniere.description}
        />
      ) : null}

      <FormField
        id={champId}
        label={estCode ? "Code à 6 chiffres" : "Code de secours"}
        required
      >
        {(controlProps) => (
          <Input
            {...controlProps}
            type="text"
            name={champId}
            inputMode={estCode ? "numeric" : "text"}
            autoComplete={estCode ? "one-time-code" : "off"}
            autoCapitalize={estCode ? "none" : "characters"}
            spellCheck={false}
            maxLength={estCode ? 6 : 11}
            value={saisie}
            onChange={(event) => {
              setSaisie(event.target.value);
              if (banniere) setBanniere(null);
            }}
            disabled={enEnvoi}
          />
        )}
      </FormField>

      <p className="text-caption text-neutral-700">
        {estCode
          ? "Saisissez le code généré par votre application d'authentification."
          : "Chaque code de secours ne peut être utilisé qu'une seule fois."}
      </p>

      <Button
        type="submit"
        loading={enEnvoi}
        loadingText="Vérification en cours…"
        className="w-full"
      >
        Vérifier
      </Button>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <Button
          variant="ghost"
          size="sm"
          type="button"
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
          variant="ghost"
          size="sm"
          type="button"
          onClick={annuler}
          disabled={enEnvoi}
        >
          Annuler et revenir à la connexion
        </Button>
      </div>
    </form>
  );
}
