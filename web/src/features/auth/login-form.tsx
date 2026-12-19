"use client";

import * as React from "react";
import Link from "next/link";
import { CircleAlert } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { connecter } from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  enregistrerDefiMfa,
  enregistrerEnrolementMfa,
} from "@/lib/auth/mfa";
import { enregistrerSelection } from "@/lib/auth/selection";
import { validateEmail } from "@/lib/email";
import { naviguerVers } from "@/lib/navigation";

/**
 * Formulaire de connexion e-mail + mot de passe (US-02-02, US-02-04,
 * US-02-08, UX-AUTH-01).
 *
 * Validation client miroir de l'API (format d'e-mail, présence du mot de
 * passe), puis appel du BFF same-origin. Les messages d'erreur sont génériques
 * et ne permettent jamais d'énumérer les comptes ; une limitation de
 * tentatives (429) affiche le message générique et, si le serveur le fournit,
 * le délai `Retry-After`. Les comptes désactivés et les établissements
 * inactifs ne sont révélés qu'après preuve du mot de passe.
 *
 * Au succès, les caches locaux sont purgés puis la navigation se fait en
 * pleine page : vers la vérification du second facteur (UX-AUTH-04) si le MFA
 * est actif (ticket de défi court conservé en `sessionStorage`), vers
 * l'enrôlement MFA obligatoire (UX-AUTH-03) pour un rôle sensible sans MFA
 * (ticket d'enrôlement court), vers l'écran de sélection (UX-AUTH-02) si
 * plusieurs appartenances exigent un choix, sinon directement vers l'espace de
 * l'établissement unique.
 */

type ErreursChamp = {
  email?: string;
  password?: string;
};

type IssueFinale = {
  titre: string;
  description: string;
};

const ISSUES_FINALES: Readonly<Record<string, IssueFinale>> = {
  ACCOUNT_DISABLED: {
    titre: "Ce compte est désactivé.",
    description: "Contactez votre établissement pour réactiver votre accès.",
  },
  TENANT_INACTIVE: {
    titre: "Cet établissement n'est pas actif.",
    description:
      "Contactez votre établissement pour connaître les modalités d'accès.",
  },
  NO_ACTIVE_MEMBERSHIP: {
    titre: "Aucun établissement actif n'est associé à ce compte.",
    description: "Contactez votre établissement pour vérifier votre accès.",
  },
};

type ErreurBanniere = {
  titre: string;
  description?: string;
};

type Etat =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "refus"; issue: IssueFinale };

function analyserDetailsValidation(details: string[]): ErreursChamp {
  const champs: ErreursChamp = {};
  for (const detail of details) {
    if (detail.startsWith("email : ")) {
      champs.email = champs.email ?? detail.slice("email : ".length);
    } else if (detail.startsWith("password : ")) {
      champs.password = champs.password ?? detail.slice("password : ".length);
    }
  }
  return champs;
}

function BanniereErreur({ titre, description }: ErreurBanniere) {
  return (
    <div
      role="alert"
      data-slot="erreur-connexion"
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

function IssueFinaleCard({ issue }: { issue: IssueFinale }) {
  return (
    <div
      role="alert"
      data-slot="issue-finale"
      className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
    >
      <CircleAlert
        aria-hidden="true"
        className="mt-0.5 size-5 shrink-0 text-danger-600"
      />
      <div className="flex flex-1 flex-col gap-1">
        <p className="text-small font-semibold text-neutral-950">
          {issue.titre}
        </p>
        <p className="text-small text-neutral-700">{issue.description}</p>
      </div>
    </div>
  );
}

export function LoginForm() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "saisie" });
  const [email, setEmail] = React.useState("");
  const [motDePasse, setMotDePasse] = React.useState("");
  const [visible, setVisible] = React.useState(false);
  const [erreurs, setErreurs] = React.useState<ErreursChamp>({});
  const [resume, setResume] = React.useState<FormErrorSummaryItem[]>([]);
  const [banniere, setBanniere] = React.useState<ErreurBanniere | null>(null);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(null);
  const enCoursRef = React.useRef(false);
  const resumeRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (resume.length > 0) {
      resumeRef.current?.focus();
    }
  }, [resume]);

  function signalerErreurs(prochaines: ErreursChamp) {
    setErreurs(prochaines);
    const items: FormErrorSummaryItem[] = [];
    if (prochaines.email) {
      items.push({
        fieldId: "email",
        label: "Adresse e-mail",
        message: prochaines.email,
      });
    }
    if (prochaines.password) {
      items.push({
        fieldId: "password",
        label: "Mot de passe",
        message: prochaines.password,
      });
    }
    setResume(items);
  }

  async function envoyer() {
    if (enCoursRef.current) return;
    setPanne(null);
    setBanniere(null);

    const erreurEmail = validateEmail(email);
    const erreurMotDePasse =
      motDePasse === "" ? "Le mot de passe est obligatoire." : null;
    if (erreurEmail || erreurMotDePasse) {
      signalerErreurs({
        email: erreurEmail ?? undefined,
        password: erreurMotDePasse ?? undefined,
      });
      return;
    }

    enCoursRef.current = true;
    setErreurs({});
    setResume([]);
    setEtat({ phase: "envoi" });

    try {
      const resultat = await connecter(email.trim(), motDePasse);

      if (resultat.ok) {
        setMotDePasse("");
        purgerCachesLocaux();
        if ("mfa_required" in resultat.donnees) {
          enregistrerDefiMfa({
            mfa_ticket: resultat.donnees.mfa_ticket,
            mfa_expires_in: resultat.donnees.mfa_expires_in,
            user_id: resultat.donnees.user_id,
            email: resultat.donnees.email,
          });
          naviguerVers("/connexion/mfa");
          return;
        }
        if ("mfa_enrollment_required" in resultat.donnees) {
          enregistrerEnrolementMfa({
            mfa_enrollment_ticket: resultat.donnees.mfa_enrollment_ticket,
            mfa_enrollment_expires_in:
              resultat.donnees.mfa_enrollment_expires_in,
            user_id: resultat.donnees.user_id,
            email: resultat.donnees.email,
          });
          naviguerVers("/mfa/configuration");
          return;
        }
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
        // L'état reste « envoi » pendant la navigation pleine page : aucun
        // second appel ne peut être déclenché.
        return;
      }

      const issue = ISSUES_FINALES[resultat.code];
      if (issue) {
        setEtat({ phase: "refus", issue });
        return;
      }

      if (resultat.code === "INVALID_CREDENTIALS") {
        setEtat({ phase: "saisie" });
        setBanniere({ titre: "Adresse e-mail ou mot de passe incorrect." });
        return;
      }

      if (resultat.code === "TOO_MANY_ATTEMPTS") {
        setEtat({ phase: "saisie" });
        const secondes = resultat.retryAfterSeconds;
        setBanniere({
          titre:
            "Trop de tentatives de connexion. Réessayez dans quelques instants.",
          description: secondes
            ? `Délai conseillé avant une nouvelle tentative : ${secondes} ${secondes > 1 ? "secondes" : "seconde"}.`
            : undefined,
        });
        return;
      }

      if (resultat.code === "VALIDATION_ERROR") {
        setEtat({ phase: "saisie" });
        const champs = analyserDetailsValidation(resultat.details);
        if (champs.email || champs.password) {
          signalerErreurs(champs);
        } else {
          setBanniere({
            titre: "Vérifiez les champs saisis et réessayez.",
          });
        }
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

  if (etat.phase === "refus") {
    return (
      <div className="flex flex-col gap-4">
        <IssueFinaleCard issue={etat.issue} />
        <Button
          variant="secondary"
          type="button"
          onClick={() => {
            setMotDePasse("");
            setBanniere(null);
            setPanne(null);
            setErreurs({});
            setResume([]);
            setEtat({ phase: "saisie" });
          }}
        >
          Revenir au formulaire
        </Button>
      </div>
    );
  }

  const enEnvoi = etat.phase === "envoi";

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

      {banniere ? (
        <BanniereErreur
          titre={banniere.titre}
          description={banniere.description}
        />
      ) : null}

      <FormErrorSummary ref={resumeRef} errors={resume} />

      <FormField id="email" label="Adresse e-mail" required error={erreurs.email}>
        {(controlProps) => (
          <Input
            {...controlProps}
            type="email"
            name="email"
            inputMode="email"
            autoComplete="email"
            autoCapitalize="none"
            spellCheck={false}
            value={email}
            onChange={(event) => {
              setEmail(event.target.value);
              if (erreurs.email) {
                setErreurs((actuelles) => ({
                  ...actuelles,
                  email: undefined,
                }));
              }
              if (resume.length > 0) setResume([]);
              if (banniere) setBanniere(null);
            }}
            disabled={enEnvoi}
          />
        )}
      </FormField>

      <FormField
        id="password"
        label="Mot de passe"
        required
        error={erreurs.password}
      >
        {(controlProps) => (
          <div className="flex flex-col gap-2">
            <Input
              {...controlProps}
              type={visible ? "text" : "password"}
              name="password"
              autoComplete="current-password"
              autoCapitalize="none"
              spellCheck={false}
              value={motDePasse}
              onChange={(event) => {
                setMotDePasse(event.target.value);
                if (erreurs.password) {
                  setErreurs((actuelles) => ({
                    ...actuelles,
                    password: undefined,
                  }));
                }
                if (resume.length > 0) setResume([]);
                if (banniere) setBanniere(null);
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
              <Link
                href="/mot-de-passe-oublie"
                className="text-small font-medium text-brand-700 underline-offset-4 hover:underline focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus"
              >
                Mot de passe oublié ?
              </Link>
            </div>
          </div>
        )}
      </FormField>

      <Button
        type="submit"
        loading={enEnvoi}
        loadingText="Connexion en cours…"
        className="w-full"
      >
        Se connecter
      </Button>
    </form>
  );
}
