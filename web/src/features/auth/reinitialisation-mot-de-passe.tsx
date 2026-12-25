"use client";

import * as React from "react";
import Link from "next/link";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { Button } from "@/components/ui/button";
import { BoutonEtape, CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import { Issue, type IssueFinale } from "@/features/auth/issue";
import { reinitialiserMotDePasse } from "@/lib/api/auth";
import { PASSWORD_RULES_HELP, validatePassword } from "@/lib/password-policy";

/**
 * Réinitialisation de mot de passe (US-02-07, UX-AUTH-05) : définition du
 * nouveau mot de passe, validation client miroir de la politique serveur,
 * puis appel du BFF same-origin avec le jeton porté par `?token=…` (usage
 * unique, jamais affiché ni journalisé). Les états terminaux (mot de passe
 * réinitialisé, lien expiré ou invalide) remplacent le formulaire ; une panne
 * de service conserve la saisie et propose « Réessayer ».
 */

const ISSUE_SUCCES: IssueFinale = {
  ton: "succes",
  titre: "Votre mot de passe est réinitialisé.",
  description:
    "Vous pouvez maintenant vous connecter avec votre nouveau mot de passe. Par sécurité, toutes vos sessions actives ont été déconnectées.",
};

const ISSUE_EXPIRE: IssueFinale = {
  ton: "erreur",
  titre: "Ce lien de réinitialisation a expiré.",
  description:
    "Demandez un nouveau lien de réinitialisation pour recevoir un e-mail valable 60 minutes.",
};

const ISSUE_INVALIDE: IssueFinale = {
  ton: "erreur",
  titre: "Ce lien de réinitialisation n'est pas valide.",
  description:
    "Il est peut-être incomplet ou a déjà été utilisé. Demandez un nouveau lien de réinitialisation pour recevoir un nouvel e-mail.",
};

type Etat =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "final"; type: "succes" | "expire" | "invalide" };

const ISSUES_FINALES: Record<
  "succes" | "expire" | "invalide",
  IssueFinale
> = {
  succes: ISSUE_SUCCES,
  expire: ISSUE_EXPIRE,
  invalide: ISSUE_INVALIDE,
};

export type ReinitialisationMotDePasseProps = {
  /** Jeton de réinitialisation issu du lien reçu par e-mail (`?token=…`). */
  token: string;
};

export function ReinitialisationMotDePasse({
  token,
}: ReinitialisationMotDePasseProps) {
  const [etat, setEtat] = React.useState<Etat>(() =>
    token ? { phase: "saisie" } : { phase: "final", type: "invalide" },
  );
  const [motDePasse, setMotDePasse] = React.useState("");
  const [erreursChamp, setErreursChamp] = React.useState<string[]>([]);
  const [resume, setResume] = React.useState<FormErrorSummaryItem[]>([]);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(
    null,
  );
  const enCoursRef = React.useRef(false);
  const resumeRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (resume.length > 0) {
      resumeRef.current?.focus();
    }
  }, [resume]);

  function signalerErreursChamp(messages: string[]) {
    setErreursChamp(messages);
    setResume(
      messages.map((message) => ({
        fieldId: "password",
        label: "Nouveau mot de passe",
        message,
      })),
    );
  }

  async function envoyer() {
    if (enCoursRef.current) return;
    setPanne(null);

    if (!token) {
      setEtat({ phase: "final", type: "invalide" });
      return;
    }

    const violations = validatePassword(motDePasse);
    if (violations.length > 0) {
      signalerErreursChamp(violations);
      return;
    }

    enCoursRef.current = true;
    setErreursChamp([]);
    setResume([]);
    setEtat({ phase: "envoi" });

    try {
      const resultat = await reinitialiserMotDePasse(token, motDePasse);

      if (resultat.ok) {
        setMotDePasse("");
        setEtat({ phase: "final", type: "succes" });
        return;
      }

      if (resultat.code === "PASSWORD_RESET_TOKEN_EXPIRED") {
        setMotDePasse("");
        setEtat({ phase: "final", type: "expire" });
        return;
      }

      if (resultat.code === "PASSWORD_RESET_TOKEN_INVALID") {
        setMotDePasse("");
        setEtat({ phase: "final", type: "invalide" });
        return;
      }

      if (resultat.code === "PASSWORD_POLICY_VIOLATION") {
        setEtat({ phase: "saisie" });
        signalerErreursChamp(
          resultat.details.length > 0
            ? resultat.details
            : [
                "Le mot de passe ne respecte pas la politique de sécurité.",
              ],
        );
        return;
      }

      if (resultat.code === "VALIDATION_ERROR") {
        setEtat({ phase: "saisie" });
        signalerErreursChamp([
          "Le mot de passe est obligatoire. Rechargez le lien de réinitialisation si le problème persiste.",
        ]);
        return;
      }

      // Panne de service, erreur interne ou réseau : la saisie est conservée
      // et l'utilisateur peut réessayer (référence copiable si fournie).
      setEtat({ phase: "saisie" });
      setPanne({ requestId: resultat.requestId });
    } finally {
      enCoursRef.current = false;
    }
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void envoyer();
  }

  if (etat.phase === "final") {
    const issue = ISSUES_FINALES[etat.type];
    if (etat.type === "succes") {
      return (
        <Issue issue={issue}>
          <Button asChild className={CLASSES_BOUTON}>
            <Link href="/connexion">Se connecter</Link>
          </Button>
        </Issue>
      );
    }
    return (
      <Issue issue={issue}>
        <Button asChild className={CLASSES_BOUTON}>
          <Link href="/mot-de-passe-oublie">Demander un nouveau lien</Link>
        </Button>
        <Button asChild variant="secondary" className={CLASSES_BOUTON}>
          <Link href="/connexion">Retour à la connexion</Link>
        </Button>
      </Issue>
    );
  }

  const enEnvoi = etat.phase === "envoi";

  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Réinitialiser votre mot de passe">
        Choisissez un nouveau mot de passe pour retrouver l&apos;accès à votre
        espace.
      </EnteteEtape>

      <form noValidate onSubmit={soumettre} className="flex flex-col gap-5">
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

        <FormErrorSummary ref={resumeRef} errors={resume} />

        <ChampMotDePasse
          id="password"
          label="Nouveau mot de passe"
          autoComplete="new-password"
          avecForce
          aide={PASSWORD_RULES_HELP}
          valeur={motDePasse}
          erreur={erreursChamp.length > 0 ? erreursChamp.join(" ") : undefined}
          disabled={enEnvoi}
          onChange={(valeur) => {
            setMotDePasse(valeur);
            if (erreursChamp.length > 0) setErreursChamp([]);
            if (resume.length > 0) setResume([]);
          }}
        />

        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Enregistrement en cours…"
          className="mt-2"
        >
          Définir le mot de passe
        </BoutonEtape>
      </form>
    </div>
  );
}
