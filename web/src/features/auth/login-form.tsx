"use client";

import * as React from "react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  BoutonEtape,
  CLASSES_BOUTON,
  CLASSES_CHAMP,
} from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import { Issue } from "@/features/auth/issue";
import { PAGE_ECOLE_FERMEE } from "@/features/donnees-ecole/types";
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
    description:
      "Il est bloqué sur toute la plateforme. Votre établissement peut contacter le support pour vous.",
  },
  TENANT_INACTIVE: {
    titre: "Cet établissement n'est pas actif.",
    description:
      "Contactez votre établissement pour connaître les modalités d'accès.",
  },
  NO_ACTIVE_MEMBERSHIP: {
    titre: "Aucun établissement actif n'est associé à ce compte.",
    description:
      "Votre accès a pu être fermé. Votre établissement peut le rouvrir depuis la liste de ses utilisateurs.",
  },
};

type ErreurBanniere = {
  titre: string;
  description?: string;
};

type Etat =
  | { phase: "saisie" }
  | { phase: "envoi" }
  | { phase: "entree" }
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

export function LoginForm() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "saisie" });
  const [email, setEmail] = React.useState("");
  const [motDePasse, setMotDePasse] = React.useState("");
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
        setEtat({ phase: "entree" });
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
        // L'état reste « entree » pendant la navigation pleine page : aucun
        // second appel ne peut être déclenché.
        return;
      }

      if (resultat.code === "SCHOOL_CLOSED_OWNER") {
        // École fermée : son propriétaire n'y entre plus, mais en reprend les données.
        setMotDePasse("");
        purgerCachesLocaux();
        naviguerVers(PAGE_ECOLE_FERMEE);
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
      <Issue issue={{ ton: "erreur", ...etat.issue }}>
        <Button
          variant="secondary"
          className={CLASSES_BOUTON}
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
      </Issue>
    );
  }

  const fait = etat.phase === "entree";
  const enEnvoi = etat.phase === "envoi" || fait;

  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape
        titre="Bienvenue"
        precision="Connectez-vous à votre espace."
      />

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

        {banniere ? (
          <Alerte ton="danger" titre={banniere.titre}>
            {banniere.description}
          </Alerte>
        ) : null}

        <FormErrorSummary ref={resumeRef} errors={resume} />

        <FormField
          id="email"
          label="Adresse e-mail"
          required
          error={erreurs.email}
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
              className={CLASSES_CHAMP}
            />
          )}
        </FormField>

        <ChampMotDePasse
          id="password"
          label="Mot de passe"
          autoComplete="current-password"
          valeur={motDePasse}
          erreur={erreurs.password}
          disabled={enEnvoi}
          onChange={(valeur) => {
            setMotDePasse(valeur);
            if (erreurs.password) {
              setErreurs((actuelles) => ({
                ...actuelles,
                password: undefined,
              }));
            }
            if (resume.length > 0) setResume([]);
            if (banniere) setBanniere(null);
          }}
        />

        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Connexion en cours…"
          fait={fait}
          libelleFait="Vous êtes connecté"
          className="mt-2"
        >
          Se connecter
        </BoutonEtape>

        <Link
          href="/mot-de-passe-oublie"
          className="inline-flex min-h-11 items-center self-start text-small font-semibold text-action underline-offset-4 hover:underline"
        >
          Mot de passe oublié ?
        </Link>
      </form>

      <div className="flex flex-col gap-1 border-t border-separateur pt-5 text-small text-texte-2">
        <p>Accès parent : demandez votre invitation à l&apos;école.</p>
        <p>
          Votre école n&apos;est pas encore inscrite ?{" "}
          <Link
            href="/inscription-ecole"
            className="inline-flex min-h-11 items-center font-semibold text-action underline-offset-4 hover:underline"
          >
            Inscrire mon école
          </Link>
        </p>
      </div>
    </div>
  );
}
