"use client";

import * as React from "react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { FormErrorSummary, type FormErrorSummaryItem } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  BoutonEtape,
  CLASSES_BOUTON,
  CLASSES_CHAMP,
} from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { EnCours } from "@/features/auth/en-cours";
import { Issue, type IssueFinale } from "@/features/auth/issue";
import { LienConnexion } from "@/features/auth/lien-connexion";
import {
  renvoyerVerificationEmail,
  verifierEmail,
} from "@/lib/api/auth";
import { normaliserEmail, validateEmail } from "@/lib/email";

/**
 * Vérification d'adresse e-mail (US-02-03, UX-AUTH-06) : au chargement, le
 * jeton porté par `?token=…` est consommé auprès du BFF same-origin (usage
 * unique, jamais rejoué ni journalisé). L'état terminal est soit un succès
 * avec accès à la connexion, soit un échec (lien invalide ou expiré) qui
 * propose le renvoi d'un nouvel e-mail. Une panne de service propose
 * « Réessayer » sans rejouer le jeton en boucle.
 */

const ISSUE_SUCCES: IssueFinale = {
  ton: "succes",
  titre: "Votre adresse e-mail est vérifiée.",
  description:
    "Vous pouvez maintenant vous connecter à votre espace avec votre adresse e-mail et votre mot de passe.",
};

const ISSUE_EXPIRE: IssueFinale = {
  ton: "erreur",
  titre: "Ce lien de vérification a expiré.",
  description:
    "Demandez un nouvel e-mail de vérification pour recevoir un nouveau lien valable 24 heures.",
};

const ISSUE_INVALIDE: IssueFinale = {
  ton: "erreur",
  titre: "Ce lien de vérification n'est pas valide.",
  description:
    "Il est peut-être incomplet ou a déjà été utilisé. Demandez un nouvel e-mail de vérification pour recevoir un nouveau lien.",
};

const ISSUE_RENVOI: IssueFinale = {
  ton: "succes",
  titre: "E-mail de vérification renvoyé.",
  description:
    "Si un compte non vérifié correspond à cette adresse, vous recevrez un nouvel e-mail avec un lien de vérification.",
};

type EtatVerification =
  | { phase: "verification" }
  | { phase: "succes" }
  | { phase: "issue"; type: "expire" | "invalide" }
  | { phase: "panne"; requestId?: string };

type EtatRenvoi =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "envoye" }
  | { phase: "panne"; requestId?: string };

function FormulaireRenvoi() {
  const [etat, setEtat] = React.useState<EtatRenvoi>({ phase: "saisie" });
  const [email, setEmail] = React.useState("");
  const [erreursChamp, setErreursChamp] = React.useState<string[]>([]);
  const [resume, setResume] = React.useState<FormErrorSummaryItem[]>([]);
  const enCoursRef = React.useRef(false);
  const resumeRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (resume.length > 0) {
      resumeRef.current?.focus();
    }
  }, [resume]);

  function signalerErreur(message: string) {
    setErreursChamp([message]);
    setResume([
      { fieldId: "email", label: "Adresse e-mail", message },
    ]);
  }

  async function renvoyer() {
    if (enCoursRef.current) return;
    setEtat({ phase: "saisie" });

    const erreurEmail = validateEmail(email);
    if (erreurEmail) {
      signalerErreur(erreurEmail);
      return;
    }

    enCoursRef.current = true;
    setErreursChamp([]);
    setResume([]);
    setEtat({ phase: "envoi" });

    try {
      const resultat = await renvoyerVerificationEmail(
        normaliserEmail(email),
      );

      if (resultat.ok) {
        setEmail("");
        setEtat({ phase: "envoye" });
        return;
      }

      if (resultat.code === "VALIDATION_ERROR") {
        setEtat({ phase: "saisie" });
        signalerErreur(
          resultat.details.length > 0
            ? resultat.details.join(" ")
            : "L'adresse e-mail n'est pas valide.",
        );
        return;
      }

      setEtat({ phase: "saisie" });
      setEtat({ phase: "panne", requestId: resultat.requestId });
    } finally {
      enCoursRef.current = false;
    }
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void renvoyer();
  }

  if (etat.phase === "envoye") {
    return (
      <Alerte ton="succes" titre={ISSUE_RENVOI.titre}>
        {ISSUE_RENVOI.description}
      </Alerte>
    );
  }

  const enEnvoi = etat.phase === "envoi";

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-5">
      <h2 className="text-title font-semibold text-texte-1">
        Renvoyer l&apos;e-mail de vérification
      </h2>

      {etat.phase === "panne" ? (
        <ErrorState
          description="Réessayez. Si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            setEtat({ phase: "saisie" });
            void renvoyer();
          }}
        />
      ) : null}

      <FormErrorSummary ref={resumeRef} errors={resume} />

      <FormField
        id="email"
        label="Adresse e-mail"
        required
        error={erreursChamp.length > 0 ? erreursChamp.join(" ") : undefined}
      >
        {(controlProps) => (
          <Input
            {...controlProps}
            type="email"
            name="email"
            autoComplete="email"
            autoCapitalize="none"
            spellCheck={false}
            placeholder="vous@exemple.cd"
            value={email}
            onChange={(event) => {
              setEmail(event.target.value);
              if (erreursChamp.length > 0) setErreursChamp([]);
              if (resume.length > 0) setResume([]);
            }}
            disabled={enEnvoi}
            className={CLASSES_CHAMP}
          />
        )}
      </FormField>

      <BoutonEtape
        type="submit"
        loading={enEnvoi}
        loadingText="Envoi en cours…"
        className="mt-2"
      >
        Renvoyer l&apos;e-mail
      </BoutonEtape>
    </form>
  );
}

export type VerificationEmailProps = {
  /** Jeton de vérification issu du lien reçu par e-mail (`?token=…`). */
  token: string;
};

export function VerificationEmail({ token }: VerificationEmailProps) {
  const [etat, setEtat] = React.useState<EtatVerification>(() =>
    token
      ? { phase: "verification" }
      : { phase: "issue", type: "invalide" },
  );
  // Le jeton est à usage unique : la vérification automatique ne doit partir
  // qu'une seule fois par montage (y compris en mode StrictMode).
  const lanceRef = React.useRef(false);

  const verifier = React.useCallback(async () => {
    if (!token) {
      setEtat({ phase: "issue", type: "invalide" });
      return;
    }

    setEtat({ phase: "verification" });
    const resultat = await verifierEmail(token);

    if (resultat.ok) {
      setEtat({ phase: "succes" });
      return;
    }

    if (resultat.code === "EMAIL_VERIFICATION_TOKEN_EXPIRED") {
      setEtat({ phase: "issue", type: "expire" });
      return;
    }

    if (
      resultat.code === "EMAIL_VERIFICATION_TOKEN_INVALID" ||
      resultat.code === "VALIDATION_ERROR"
    ) {
      setEtat({ phase: "issue", type: "invalide" });
      return;
    }

    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, [token]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void verifier();
  }, [verifier]);

  if (etat.phase === "succes") {
    return (
      <Issue issue={ISSUE_SUCCES}>
        <Button asChild className={CLASSES_BOUTON}>
          <Link href="/connexion">Se connecter</Link>
        </Button>
      </Issue>
    );
  }

  if (etat.phase === "issue") {
    return (
      <div className="flex flex-col gap-10">
        <Issue issue={etat.type === "expire" ? ISSUE_EXPIRE : ISSUE_INVALIDE} />
        <FormulaireRenvoi />
        <LienConnexion />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Vérifier votre adresse e-mail">
        Confirmez votre adresse e-mail pour sécuriser l&apos;accès à votre
        établissement.
      </EnteteEtape>
      {etat.phase === "panne" ? (
        <ErrorState
          description="La vérification n'a pas pu aboutir. Réessayez ; si le problème persiste, demandez un nouvel e-mail de vérification."
          requestId={etat.requestId}
          onRetry={() => {
            void verifier();
          }}
        />
      ) : (
        <EnCours>Vérification de votre adresse e-mail…</EnCours>
      )}
    </div>
  );
}
