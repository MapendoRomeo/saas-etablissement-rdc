"use client";

import * as React from "react";
import Link from "next/link";
import { ErrorState } from "@/components/patterns/error-state";
import { FormErrorSummary, type FormErrorSummaryItem } from "@/components/patterns/form-error-summary";
import { Button } from "@/components/ui/button";
import { BoutonEtape, CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import { Issue, type IssueFinale } from "@/features/auth/issue";
import { accepterInvitation } from "@/lib/api/iam";
import { PASSWORD_RULES_HELP, validatePassword } from "@/lib/password-policy";

/**
 * Formulaire d'activation d'invitation (US-02-01, UX-AUTH-07) : définition du
 * mot de passe, validation client miroir de la politique serveur, puis appel
 * du BFF. Les états terminaux (succès, invitation invalide, compte désactivé,
 * établissement inactif, appartenance déjà active) remplacent le formulaire ;
 * une panne de service conserve la saisie et propose « Réessayer ».
 */

const ISSUES_FINALES: Readonly<Record<string, IssueFinale>> = {
  INVITATION_INVALID: {
    ton: "erreur",
    titre: "Cette invitation n'est pas valide.",
    description:
      "Elle est peut-être expirée ou a déjà été utilisée. Demandez une nouvelle invitation à votre établissement.",
  },
  TENANT_INACTIVE: {
    ton: "erreur",
    titre: "Cet établissement n'est pas actif.",
    description:
      "Contactez votre établissement pour connaître les modalités d'accès.",
  },
  ACCOUNT_DISABLED: {
    ton: "erreur",
    titre: "Ce compte est désactivé.",
    description:
      "Contactez votre établissement pour réactiver votre accès.",
  },
  MEMBERSHIP_ALREADY_ACTIVE: {
    ton: "info",
    titre: "Vous êtes déjà membre actif de cet établissement.",
    description: "Aucune autre action n'est nécessaire.",
  },
};

function issueSucces(
  compteCree: boolean,
  verificationEmailEnvoye: boolean,
): IssueFinale {
  if (!compteCree) {
    return {
      ton: "succes",
      titre: "Votre accès à cet établissement est activé.",
      description:
        "Votre compte existant est conservé : votre mot de passe reste inchangé. Vous pouvez vous connecter avec vos identifiants habituels.",
    };
  }
  return {
    ton: "succes",
    titre: "Votre compte est activé.",
    description: verificationEmailEnvoye
      ? "Un e-mail de vérification vous a été envoyé : ouvrez le lien qu'il contient pour vérifier votre adresse e-mail. Vous pouvez déjà vous connecter avec votre adresse e-mail et le mot de passe que vous venez de définir."
      : "Vous pouvez maintenant vous connecter avec votre adresse e-mail et le mot de passe que vous venez de définir.",
  };
}

type Etat =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "final"; issue: IssueFinale };

export type ActivationFormProps = {
  /** Jeton d'invitation issu du lien reçu par l'invité (`?token=…`). */
  token: string;
};

export function ActivationForm({ token }: ActivationFormProps) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "saisie" });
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
        label: "Mot de passe",
        message,
      })),
    );
  }

  async function envoyer() {
    if (enCoursRef.current) return;
    setPanne(null);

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
      const resultat = await accepterInvitation(token, motDePasse);

      if (resultat.ok) {
        setMotDePasse("");
        setEtat({
          phase: "final",
          issue: issueSucces(
            resultat.donnees.account_created,
            resultat.donnees.verification_email_sent === true,
          ),
        });
        return;
      }

      const issue = ISSUES_FINALES[resultat.code];
      if (issue) {
        setEtat({ phase: "final", issue });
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
          "Le mot de passe est obligatoire. Rechargez le lien d'invitation si le problème persiste.",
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
    const { ton } = etat.issue;
    return (
      <Issue issue={etat.issue}>
        <Button
          asChild
          variant={ton === "erreur" ? "secondary" : "primary"}
          className={CLASSES_BOUTON}
        >
          <Link href="/connexion">
            {ton === "erreur" ? "Retour à la connexion" : "Se connecter"}
          </Link>
        </Button>
      </Issue>
    );
  }

  const enEnvoi = etat.phase === "envoi";

  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Activer votre invitation">
        Choisissez le mot de passe qui protégera l&apos;accès à votre
        établissement.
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
          label="Mot de passe"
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
          loadingText="Activation en cours…"
          className="mt-2"
        >
          Activer mon compte
        </BoutonEtape>
      </form>
    </div>
  );
}
