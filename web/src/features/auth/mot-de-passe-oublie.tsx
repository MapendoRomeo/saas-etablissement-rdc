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
import { demanderReinitialisationMotDePasse } from "@/lib/api/auth";
import { normaliserEmail, validateEmail } from "@/lib/email";

/**
 * Demande de réinitialisation de mot de passe (US-02-07, UX-AUTH-05) : saisie
 * de l'adresse e-mail, validation client miroir du format, puis appel du BFF
 * same-origin. La confirmation est toujours générique (aucune énumération de
 * comptes) : l'interface ne dit jamais si l'adresse correspond à un compte.
 * Une panne de service conserve la saisie et propose « Réessayer ».
 */

type TonIssue = "succes" | "info" | "erreur";

type IssueFinale = {
  ton: TonIssue;
  titre: string;
  description: string;
};

const ISSUE_CONFIRMATION: IssueFinale = {
  ton: "succes",
  titre: "Demande envoyée.",
  description:
    "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé. Le lien qu'il contient est valable 60 minutes et ne peut être utilisé qu'une seule fois.",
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

type Etat =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "confirme" }
  | { phase: "panne"; requestId?: string };

export function MotDePasseOublieForm() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "saisie" });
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
    setResume([{ fieldId: "email", label: "Adresse e-mail", message }]);
  }

  async function demander() {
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
      const resultat = await demanderReinitialisationMotDePasse(
        normaliserEmail(email),
      );

      if (resultat.ok) {
        setEmail("");
        setEtat({ phase: "confirme" });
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

      setEtat({ phase: "panne", requestId: resultat.requestId });
    } finally {
      enCoursRef.current = false;
    }
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void demander();
  }

  if (etat.phase === "confirme") {
    return (
      <IssueCard issue={ISSUE_CONFIRMATION}>
        <div>
          <Button asChild variant="secondary" className="w-full">
            <Link href="/connexion">Retour à la connexion</Link>
          </Button>
        </div>
      </IssueCard>
    );
  }

  const enEnvoi = etat.phase === "envoi";

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
      {etat.phase === "panne" ? (
        <ErrorState
          description="Réessayez. Si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void demander();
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
            inputMode="email"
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
          />
        )}
      </FormField>

      <Button
        type="submit"
        loading={enEnvoi}
        loadingText="Envoi en cours…"
        className="w-full"
      >
        Envoyer le lien
      </Button>
    </form>
  );
}
