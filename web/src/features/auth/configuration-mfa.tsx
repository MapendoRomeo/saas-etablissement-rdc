"use client";

import * as React from "react";
import { CircleAlert, Download, ShieldCheck } from "lucide-react";
import qrcode from "qrcode-generator";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  chargerEtatMfa,
  confirmerEnrolementMfa,
  demarrerEnrolementMfa,
  type EnrolementMfa,
  type SessionVerifiee,
} from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  effacerEnrolementMfa,
  lireEnrolementMfa,
} from "@/lib/auth/mfa";
import { enregistrerSelection } from "@/lib/auth/selection";
import { naviguerVers } from "@/lib/navigation";

/**
 * Configuration et activation de l'authentification multifacteur TOTP
 * (US-02-08, UX-AUTH-03, FR-AUTH-006).
 *
 * Deux points d'entrée :
 * - compte connecté (cookie de session, depuis l'espace) : l'état MFA est lu
 *   côté serveur, puis l'enrôlement démarre par la session ;
 * - rôle sensible à la connexion : un ticket d'enrôlement court (10 minutes)
 *   est lu depuis `sessionStorage` et remplace la session jusqu'à la
 *   confirmation, qui ouvre alors la session scopée (cookies `HttpOnly`) ou le
 *   choix d'établissement.
 *
 * L'activation propose un code QR et la clé manuelle Base32, puis vérifie un
 * code à 6 chiffres. Les codes de secours sont générés et affichés une seule
 * fois ; ils peuvent être téléchargés dans un fichier texte local et ne sont
 * jamais conservés en clair côté serveur. Quitter l'écran avant la fin
 * n'active pas le MFA.
 */

type Confirmation = {
  recovery_codes: string[];
  session?: SessionVerifiee;
};

type Etat =
  | { phase: "initialisation" }
  | { phase: "intro" }
  | { phase: "enrolement"; cle: EnrolementMfa }
  | { phase: "codes"; confirmation: Confirmation }
  | { phase: "deja_active" }
  | { phase: "expiree"; titre: string; description: string }
  | { phase: "panne"; requestId?: string };

type IssueExpiree = { titre: string; description: string };

const SESSION_INVALIDE: IssueExpiree = {
  titre: "Votre session n'est pas valide.",
  description:
    "Connectez-vous à nouveau pour configurer l'authentification multifacteur.",
};

const ENROLEMENT_EXPIRE: IssueExpiree = {
  titre: "Votre session d'enrôlement a expiré.",
  description:
    "Reconnectez-vous pour poursuivre la configuration de l'authentification multifacteur.",
};

type Banniere = {
  titre: string;
  description?: string;
};

function BanniereErreur({ titre, description }: Banniere) {
  return (
    <div
      role="alert"
      data-slot="erreur-configuration-mfa"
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

function genererSvgQr(uri: string): string {
  const qr = qrcode(0, "M");
  qr.addData(uri);
  qr.make();
  return qr.createSvgTag({ cellSize: 4, margin: 4, scalable: true });
}

function telechargerCodes(codes: string[], compte: string) {
  try {
    const contenu = [
      `Codes de secours — ${compte}`,
      "Chaque code ne peut être utilisé qu'une seule fois.",
      "",
      ...codes,
      "",
    ].join("\n");
    if (typeof URL.createObjectURL !== "function") return;
    const blob = new Blob([contenu], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const lien = document.createElement("a");
    lien.href = url;
    lien.download = "codes-secours.txt";
    document.body.appendChild(lien);
    lien.click();
    lien.remove();
    URL.revokeObjectURL(url);
  } catch {
    // Téléchargement indisponible : les codes restent affichés à l'écran.
  }
}

export function ConfigurationMfa() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "initialisation" });
  const [ticket, setTicket] = React.useState<string | null>(null);
  const [email, setEmail] = React.useState<string | null>(null);
  const [code, setCode] = React.useState("");
  const [erreurCode, setErreurCode] = React.useState<string | null>(null);
  const [banniere, setBanniere] = React.useState<Banniere | null>(null);
  const [panneAction, setPanneAction] = React.useState<{
    requestId?: string;
  } | null>(null);
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const enCoursRef = React.useRef(false);
  const lanceRef = React.useRef(false);

  const initialiser = React.useCallback(async () => {
    setEtat({ phase: "initialisation" });
    const enrolement = lireEnrolementMfa();
    if (enrolement) {
      setTicket(enrolement.mfa_enrollment_ticket);
      setEmail(enrolement.email);
      setEtat({ phase: "intro" });
      return;
    }
    const resultat = await chargerEtatMfa();
    if (resultat.ok) {
      if (resultat.donnees.mfa_enabled) {
        setEtat({ phase: "deja_active" });
        return;
      }
      setEtat({ phase: "intro" });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", ...SESSION_INVALIDE });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void initialiser();
  }, [initialiser]);

  function expirer(issue: IssueExpiree) {
    effacerEnrolementMfa();
    setEnEnvoi(false);
    setEtat({ phase: "expiree", ...issue });
  }

  async function demarrer() {
    if (enCoursRef.current || etat.phase !== "intro") return;
    enCoursRef.current = true;
    setEnEnvoi(true);
    setBanniere(null);
    setPanneAction(null);

    const resultat = await demarrerEnrolementMfa(ticket ?? undefined);
    enCoursRef.current = false;
    setEnEnvoi(false);

    if (resultat.ok) {
      setCode("");
      setErreurCode(null);
      setEtat({ phase: "enrolement", cle: resultat.donnees });
      return;
    }
    if (resultat.code === "MFA_ALREADY_ENABLED") {
      setEtat({ phase: "deja_active" });
      return;
    }
    if (
      resultat.code === "MFA_ENROLLMENT_TICKET_INVALID" ||
      resultat.code === "SESSION_INVALID"
    ) {
      expirer(ENROLEMENT_EXPIRE);
      return;
    }
    setPanneAction({ requestId: resultat.requestId });
  }

  async function confirmer() {
    if (enCoursRef.current || etat.phase !== "enrolement") return;
    setBanniere(null);
    setErreurCode(null);
    setPanneAction(null);

    const valeur = code.trim();
    if (valeur === "") {
      setErreurCode("Le code de vérification est obligatoire.");
      return;
    }
    if (!/^\d{6}$/.test(valeur)) {
      setErreurCode("Le code de vérification doit comporter 6 chiffres.");
      return;
    }

    enCoursRef.current = true;
    setEnEnvoi(true);
    const resultat = await confirmerEnrolementMfa(valeur, ticket ?? undefined);
    enCoursRef.current = false;
    setEnEnvoi(false);

    if (resultat.ok) {
      setCode("");
      effacerEnrolementMfa();
      setEtat({ phase: "codes", confirmation: resultat.donnees });
      return;
    }
    if (resultat.code === "MFA_CODE_INVALID") {
      setErreurCode("Code de vérification invalide ou expiré.");
      return;
    }
    if (resultat.code === "MFA_ALREADY_ENABLED") {
      setEtat({ phase: "deja_active" });
      return;
    }
    if (
      resultat.code === "MFA_ENROLLMENT_TICKET_INVALID" ||
      resultat.code === "SESSION_INVALID"
    ) {
      expirer(ENROLEMENT_EXPIRE);
      return;
    }
    if (resultat.code === "TOO_MANY_ATTEMPTS") {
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
      const detail = resultat.details.find((element) =>
        element.startsWith("code : "),
      );
      setErreurCode(
        detail
          ? detail.slice("code : ".length)
          : "Vérifiez le code saisi et réessayez.",
      );
      return;
    }
    setPanneAction({ requestId: resultat.requestId });
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void confirmer();
  }

  function continuer() {
    if (etat.phase !== "codes") return;
    const { session } = etat.confirmation;
    purgerCachesLocaux();
    if (session) {
      if (session.selection_required) {
        enregistrerSelection({
          selection_ticket: session.selection_ticket,
          selection_expires_in: session.selection_expires_in,
          user_id: session.user_id,
          email: session.email,
          memberships: session.memberships,
        });
        naviguerVers("/connexion/etablissement");
        return;
      }
      naviguerVers("/espace");
      return;
    }
    naviguerVers("/espace");
  }

  if (etat.phase === "initialisation") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de la configuration…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement de la configuration MFA n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void initialiser();
        }}
      />
    );
  }

  if (etat.phase === "expiree") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="configuration-expiree"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              {etat.titre}
            </p>
            <p className="text-small text-neutral-700">{etat.description}</p>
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

  if (etat.phase === "deja_active") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="status"
          data-slot="mfa-deja-active"
          className="flex items-start gap-3 rounded-md border border-success-600 bg-success-bg px-4 py-4"
        >
          <ShieldCheck
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-success-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              L&apos;authentification multifacteur est déjà active sur ce
              compte.
            </p>
            <p className="text-small text-neutral-700">
              Votre compte est protégé par un code de vérification à chaque
              connexion.
            </p>
          </div>
        </div>
        <Button
          type="button"
          className="w-full"
          onClick={() => naviguerVers("/espace")}
        >
          Retour à l&apos;espace
        </Button>
      </div>
    );
  }

  if (etat.phase === "intro") {
    return (
      <div className="flex flex-col gap-4">
        {email ? (
          <p className="text-small text-neutral-700">
            Compte :{" "}
            <span className="font-medium text-neutral-950">{email}</span>
          </p>
        ) : null}

        {panneAction ? (
          <ErrorState
            description="Le démarrage de l'enrôlement n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
            requestId={panneAction.requestId}
            onRetry={() => {
              setPanneAction(null);
              void demarrer();
            }}
          />
        ) : null}

        <p className="text-small text-neutral-700">
          Vous allez activer l&apos;authentification multifacteur : à chaque
          connexion, un code à 6 chiffres généré par une application
          d&apos;authentification sera demandé en plus de votre mot de passe.
        </p>
        <p className="text-small text-neutral-700">
          Préparez une application compatible TOTP (par exemple Google
          Authenticator ou Authy) avant de continuer.
        </p>
        <Button
          type="button"
          className="w-full"
          loading={enEnvoi}
          loadingText="Préparation de l'enrôlement…"
          onClick={() => {
            void demarrer();
          }}
        >
          Configurer l&apos;authentification multifacteur
        </Button>
      </div>
    );
  }

  if (etat.phase === "enrolement") {
    const { cle } = etat;
    const svgQr = genererSvgQr(cle.otpauth_uri);

    return (
      <div className="flex flex-col gap-5">
        <div className="flex flex-col gap-1">
          <h2 className="text-body font-semibold text-neutral-950">
            1. Scannez le code QR
          </h2>
          <p className="text-small text-neutral-700">
            Dans votre application d&apos;authentification, ajoutez un compte
            en scannant ce code QR pour « {cle.issuer} ».
          </p>
        </div>

        <div
          role="img"
          aria-label={`Code QR d'enrôlement pour ${cle.account_name}`}
          data-slot="qr-mfa"
          className="mx-auto aspect-square w-full max-w-64 rounded-md border border-neutral-200 bg-surface p-2 [&_svg]:size-full"
          dangerouslySetInnerHTML={{ __html: svgQr }}
        />

        <div className="flex flex-col gap-1">
          <h2 className="text-body font-semibold text-neutral-950">
            Ou saisissez la clé manuelle
          </h2>
          <p className="text-small text-neutral-700">
            Si vous ne pouvez pas scanner le code QR, saisissez cette clé dans
            votre application (compte {cle.account_name}).
          </p>
          <code
            data-slot="cle-manuelle"
            className="mt-1 block rounded-md border border-neutral-200 bg-neutral-50 px-3 py-2 text-center font-mono text-mono tracking-wider text-neutral-950 [overflow-wrap:anywhere]"
          >
            {cle.manual_key}
          </code>
        </div>

        <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
          <h2 className="text-body font-semibold text-neutral-950">
            2. Confirmez avec un code à 6 chiffres
          </h2>

          {panneAction ? (
            <ErrorState
              description="La confirmation n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
              requestId={panneAction.requestId}
              onRetry={() => {
                setPanneAction(null);
                void confirmer();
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
            id="code-confirmation-mfa"
            label="Code à 6 chiffres"
            required
            error={erreurCode ?? undefined}
          >
            {(controlProps) => (
              <Input
                {...controlProps}
                type="text"
                name="code-confirmation-mfa"
                inputMode="numeric"
                autoComplete="one-time-code"
                autoCapitalize="none"
                spellCheck={false}
                maxLength={6}
                value={code}
                onChange={(event) => {
                  setCode(event.target.value);
                  if (erreurCode) setErreurCode(null);
                  if (banniere) setBanniere(null);
                }}
                disabled={enEnvoi}
              />
            )}
          </FormField>

          <Button
            type="submit"
            loading={enEnvoi}
            loadingText="Activation en cours…"
            className="w-full"
          >
            Activer l&apos;authentification multifacteur
          </Button>
        </form>
      </div>
    );
  }

  // Phase « codes » : affichage unique des codes de secours.
  const { confirmation } = etat;
  const compte = email ?? confirmation.session?.email ?? "votre compte";

  return (
    <div className="flex flex-col gap-4">
      <div
        role="status"
        data-slot="codes-secours-affiches"
        className="flex items-start gap-3 rounded-md border border-success-600 bg-success-bg px-4 py-4"
      >
        <ShieldCheck
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-success-600"
        />
        <div className="flex flex-1 flex-col gap-1">
          <p className="text-small font-semibold text-neutral-950">
            Authentification multifacteur activée.
          </p>
          <p className="text-small text-neutral-700">
            Conservez ces codes de secours hors ligne : ils permettent de vous
            connecter si vous perdez votre application.
          </p>
        </div>
      </div>

      <div
        data-slot="avertissement-codes-secours"
        className="flex items-start gap-3 rounded-md border border-warning-600 bg-warning-bg px-4 py-4"
      >
        <CircleAlert
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-warning-600"
        />
        <p className="text-small text-neutral-950">
          Ces codes ne seront plus affichés après avoir quitté cet écran.
          Chaque code ne peut être utilisé qu&apos;une seule fois.
        </p>
      </div>

      <ul
        aria-label="Codes de secours"
        className="grid grid-cols-1 gap-2 rounded-md border border-neutral-200 bg-neutral-50 p-4 sm:grid-cols-2"
      >
        {confirmation.recovery_codes.map((valeur) => (
          <li key={valeur}>
            <code className="font-mono text-mono tracking-wider text-neutral-950">
              {valeur}
            </code>
          </li>
        ))}
      </ul>

      <Button
        type="button"
        variant="secondary"
        className="w-full"
        onClick={() => telechargerCodes(confirmation.recovery_codes, compte)}
      >
        <Download aria-hidden="true" className="size-4" />
        Télécharger les codes de secours
      </Button>

      <Button type="button" className="w-full" onClick={continuer}>
        J&apos;ai enregistré mes codes — continuer
      </Button>
    </div>
  );
}
