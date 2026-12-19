"use client";

import * as React from "react";
import { CircleAlert, CircleCheck, Info } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { FormErrorSummary, type FormErrorSummaryItem } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { accepterInvitation } from "@/lib/api/iam";
import {
  PASSWORD_RULES_HELP,
  passwordStrength,
  validatePassword,
  type PasswordStrength,
} from "@/lib/password-policy";

/**
 * Formulaire d'activation d'invitation (US-02-01, UX-AUTH-07) : définition du
 * mot de passe, validation client miroir de la politique serveur, puis appel
 * du BFF. Les états terminaux (succès, invitation invalide, compte désactivé,
 * établissement inactif, appartenance déjà active) remplacent le formulaire ;
 * une panne de service conserve la saisie et propose « Réessayer ».
 */

type TonIssue = "succes" | "info" | "erreur";

type IssueFinale = {
  ton: TonIssue;
  titre: string;
  description: string;
};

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

const classesIssue: Record<
  TonIssue,
  { bloc: string; icone: string; titre: string }
> = {
  succes: {
    bloc: "border-success-600 bg-success-bg",
    icone: "text-success-600",
    titre: "text-neutral-950",
  },
  info: {
    bloc: "border-info-600 bg-info-bg",
    icone: "text-info-600",
    titre: "text-neutral-950",
  },
  erreur: {
    bloc: "border-danger-600 bg-danger-bg",
    icone: "text-danger-600",
    titre: "text-neutral-950",
  },
};

function IssueFinaleCard({ issue }: { issue: IssueFinale }) {
  const classes = classesIssue[issue.ton];
  const Icone =
    issue.ton === "succes"
      ? CircleCheck
      : issue.ton === "info"
        ? Info
        : CircleAlert;

  return (
    <div
      role={issue.ton === "erreur" ? "alert" : "status"}
      data-slot="issue-finale"
      className={`flex items-start gap-3 rounded-md border px-4 py-4 ${classes.bloc}`}
    >
      <Icone
        aria-hidden="true"
        className={`mt-0.5 size-5 shrink-0 ${classes.icone}`}
      />
      <div className="flex flex-1 flex-col gap-1">
        <p className={`text-small font-semibold ${classes.titre}`}>
          {issue.titre}
        </p>
        <p className="text-small text-neutral-700">{issue.description}</p>
      </div>
    </div>
  );
}

const LIBELLES_FORCE: Record<PasswordStrength, string> = {
  faible: "Faible",
  moyenne: "Moyenne",
  forte: "Forte",
};

const CLASSES_FORCE: Record<PasswordStrength, string> = {
  faible: "text-danger-600",
  moyenne: "text-warning-600",
  forte: "text-success-600",
};

function ForceMotDePasse({ force }: { force: PasswordStrength }) {
  return (
    <p className="text-caption text-neutral-700">
      Force du mot de passe :{" "}
      <span className={`font-semibold ${CLASSES_FORCE[force]}`}>
        {LIBELLES_FORCE[force]}
      </span>
    </p>
  );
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
  const [visible, setVisible] = React.useState(false);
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
    return <IssueFinaleCard issue={etat.issue} />;
  }

  const enEnvoi = etat.phase === "envoi";
  const force = passwordStrength(motDePasse);

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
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

      <FormField
        id="password"
        label="Mot de passe"
        required
        help={PASSWORD_RULES_HELP}
        error={erreursChamp.length > 0 ? erreursChamp.join(" ") : undefined}
      >
        {(controlProps) => (
          <div className="flex flex-col gap-2">
            <Input
              {...controlProps}
              type={visible ? "text" : "password"}
              name="password"
              autoComplete="new-password"
              autoCapitalize="none"
              spellCheck={false}
              value={motDePasse}
              onChange={(event) => {
                setMotDePasse(event.target.value);
                if (erreursChamp.length > 0) setErreursChamp([]);
                if (resume.length > 0) setResume([]);
              }}
              disabled={enEnvoi}
            />
            <div className="flex flex-wrap items-center justify-between gap-2">
              <Button
                variant="ghost"
                size="sm"
                type="button"
                aria-pressed={visible}
                aria-controls="password"
                onClick={() => setVisible((actuelle) => !actuelle)}
                disabled={enEnvoi}
              >
                {visible ? "Masquer le mot de passe" : "Afficher le mot de passe"}
              </Button>
              {force ? <ForceMotDePasse force={force} /> : null}
            </div>
          </div>
        )}
      </FormField>

      <Button
        type="submit"
        loading={enEnvoi}
        loadingText="Activation en cours…"
        className="w-full"
      >
        Activer mon compte
      </Button>
    </form>
  );
}
