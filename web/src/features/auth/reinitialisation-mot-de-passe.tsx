"use client";

import * as React from "react";
import Link from "next/link";
import { CircleAlert, CircleCheck, Info } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { reinitialiserMotDePasse } from "@/lib/api/auth";
import {
  PASSWORD_RULES_HELP,
  passwordStrength,
  validatePassword,
  type PasswordStrength,
} from "@/lib/password-policy";

/**
 * Réinitialisation de mot de passe (US-02-07, UX-AUTH-05) : définition du
 * nouveau mot de passe, validation client miroir de la politique serveur,
 * puis appel du BFF same-origin avec le jeton porté par `?token=…` (usage
 * unique, jamais affiché ni journalisé). Les états terminaux (mot de passe
 * réinitialisé, lien expiré ou invalide) remplacent le formulaire ; une panne
 * de service conserve la saisie et propose « Réessayer ».
 */

type TonIssue = "succes" | "info" | "erreur";

type IssueFinale = {
  ton: TonIssue;
  titre: string;
  description: string;
};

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

function IssueCard({
  issue,
  children,
}: {
  issue: IssueFinale;
  children?: React.ReactNode;
}) {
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
      className={`flex flex-col gap-3 rounded-md border px-4 py-4 ${classes.bloc}`}
    >
      <div className="flex items-start gap-3">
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
      {children}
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
        <IssueCard issue={issue}>
          <div>
            <Button asChild className="w-full">
              <Link href="/connexion">Se connecter</Link>
            </Button>
          </div>
        </IssueCard>
      );
    }
    return (
      <IssueCard issue={issue}>
        <div className="flex flex-col gap-2">
          <Button asChild className="w-full">
            <Link href="/mot-de-passe-oublie">
              Demander un nouveau lien
            </Link>
          </Button>
          <Button asChild variant="secondary" className="w-full">
            <Link href="/connexion">Retour à la connexion</Link>
          </Button>
        </div>
      </IssueCard>
    );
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
        label="Nouveau mot de passe"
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
        loadingText="Enregistrement en cours…"
        className="w-full"
      >
        Définir le mot de passe
      </Button>
    </form>
  );
}
