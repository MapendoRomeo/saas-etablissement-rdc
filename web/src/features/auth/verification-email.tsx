"use client";

import * as React from "react";
import Link from "next/link";
import { CircleAlert, CircleCheck, Info } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { FormErrorSummary, type FormErrorSummaryItem } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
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

type TonIssue = "succes" | "info" | "erreur";

type IssueFinale = {
  ton: TonIssue;
  titre: string;
  description: string;
};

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
    return <IssueCard issue={ISSUE_RENVOI} />;
  }

  const enEnvoi = etat.phase === "envoi";

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
      <h2 className="text-body font-semibold text-neutral-950">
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
          />
        )}
      </FormField>

      <Button
        type="submit"
        loading={enEnvoi}
        loadingText="Envoi en cours…"
        className="w-full"
      >
        Renvoyer l&apos;e-mail
      </Button>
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

  if (etat.phase === "verification") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Vérification de votre adresse e-mail…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="La vérification n'a pas pu aboutir. Réessayez ; si le problème persiste, demandez un nouvel e-mail de vérification."
        requestId={etat.requestId}
        onRetry={() => {
          void verifier();
        }}
      />
    );
  }

  if (etat.phase === "succes") {
    return (
      <div className="flex flex-col gap-4">
        <IssueCard issue={ISSUE_SUCCES}>
          <div>
            <Button asChild className="w-full">
              <Link href="/connexion">Se connecter</Link>
            </Button>
          </div>
        </IssueCard>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <IssueCard
        issue={etat.type === "expire" ? ISSUE_EXPIRE : ISSUE_INVALIDE}
      />
      <FormulaireRenvoi />
    </div>
  );
}
