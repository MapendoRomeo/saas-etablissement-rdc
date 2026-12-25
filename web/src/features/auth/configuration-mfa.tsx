"use client";

import * as React from "react";
import { Download } from "lucide-react";
import qrcode from "qrcode-generator";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { BoutonEtape, CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampCode } from "@/features/auth/champ-code";
import { EnCours } from "@/features/auth/en-cours";
import { Issue } from "@/features/auth/issue";
import { StepUpDialog } from "@/features/auth/step-up-dialog";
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
 *   côté serveur, puis l'enrôlement démarre par la session, une fois l'identité
 *   confirmée par le mot de passe ;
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

const ENTETE = (
  <EnteteEtape titre="Authentification multifacteur">
    Renforcez la sécurité de votre compte avec une application
    d&apos;authentification.
  </EnteteEtape>
);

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
  const [identiteAConfirmer, setIdentiteAConfirmer] = React.useState(false);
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
    if (resultat.code === "STEP_UP_REQUIRED") {
      setIdentiteAConfirmer(true);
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
    if (resultat.code === "STEP_UP_REQUIRED") {
      setIdentiteAConfirmer(true);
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

  // L'étape interrompue reprend seule ; un code déjà saisi est conservé.
  const dialogueIdentite = (
    <StepUpDialog
      open={identiteAConfirmer}
      onOpenChange={setIdentiteAConfirmer}
      action="mfa.enroll"
      description="Pour protéger votre compte, confirmez que c'est bien vous."
      motDePasseSeul
      onVerified={() => {
        void (etat.phase === "intro" ? demarrer() : confirmer());
      }}
    />
  );

  if (etat.phase === "initialisation") {
    return (
      <div className="flex flex-col gap-8">
        {ENTETE}
        <EnCours>Chargement de la configuration…</EnCours>
      </div>
    );
  }

  if (etat.phase === "panne") {
    return (
      <div className="flex flex-col gap-8">
        {ENTETE}
        <ErrorState
          description="Le chargement de la configuration MFA n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void initialiser();
          }}
        />
      </div>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <Issue
        slot="configuration-expiree"
        issue={{
          ton: "erreur",
          titre: etat.titre,
          description: etat.description,
        }}
      >
        <Button
          className={CLASSES_BOUTON}
          onClick={() => naviguerVers("/connexion")}
        >
          Se reconnecter
        </Button>
      </Issue>
    );
  }

  if (etat.phase === "deja_active") {
    return (
      <Issue
        slot="mfa-deja-active"
        issue={{
          ton: "succes",
          titre:
            "L'authentification multifacteur est déjà active sur ce compte.",
          description:
            "Votre compte est protégé par un code de vérification à chaque connexion.",
        }}
      >
        <Button
          className={CLASSES_BOUTON}
          onClick={() => naviguerVers("/espace")}
        >
          Retour à l&apos;espace
        </Button>
      </Issue>
    );
  }

  if (etat.phase === "intro") {
    return (
      <div className="flex flex-col gap-8">
        {ENTETE}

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

        <div className="flex flex-col gap-4 text-body text-texte-1">
          {email ? (
            <p className="text-small break-words text-texte-2">
              Compte :{" "}
              <span className="font-semibold text-texte-1">{email}</span>
            </p>
          ) : null}
          <p>
            Vous allez activer l&apos;authentification multifacteur : à chaque
            connexion, un code à 6 chiffres généré par une application
            d&apos;authentification sera demandé en plus de votre mot de passe.
          </p>
          <p>
            Préparez une application compatible TOTP (par exemple Google
            Authenticator ou Authy) avant de continuer.
          </p>
        </div>

        <BoutonEtape
          className="h-auto min-h-13 py-3 whitespace-normal md:h-auto md:min-h-13 pointer-coarse:h-auto pointer-coarse:min-h-13"
          loading={enEnvoi}
          loadingText="Préparation de l'enrôlement…"
          onClick={() => {
            void demarrer();
          }}
        >
          Configurer l&apos;authentification multifacteur
        </BoutonEtape>
        {dialogueIdentite}
      </div>
    );
  }

  if (etat.phase === "enrolement") {
    const { cle } = etat;
    const svgQr = genererSvgQr(cle.otpauth_uri);

    return (
      <div className="flex flex-col gap-8">
        <EnteteEtape titre="Authentification multifacteur" />

        <section className="flex flex-col gap-4">
          <div className="flex flex-col gap-1">
            <h2 className="text-title font-semibold text-texte-1">
              1. Scannez le code QR
            </h2>
            <p className="text-small text-texte-2">
              Dans votre application d&apos;authentification, ajoutez un compte
              en scannant ce code QR pour « {cle.issuer} ».
            </p>
          </div>

          {/* Fond blanc dans les deux thèmes : un code QR inversé ne se lit pas. */}
          <div className="flex justify-center rounded-xl bg-sarcelle p-6">
            <div
              role="img"
              aria-label={`Code QR d'enrôlement pour ${cle.account_name}`}
              data-slot="qr-mfa"
              className="aspect-square w-full max-w-52 rounded-lg bg-sur-bouton p-2 [&_svg]:size-full"
              dangerouslySetInnerHTML={{ __html: svgQr }}
            />
          </div>

          <div className="flex flex-col gap-1">
            <h3 className="text-small font-semibold text-texte-1">
              Ou saisissez la clé manuelle
            </h3>
            <p className="text-small text-texte-2">
              Si vous ne pouvez pas scanner le code QR, saisissez cette clé dans
              votre application (compte {cle.account_name}).
            </p>
            <code
              data-slot="cle-manuelle"
              className="mt-2 block rounded-md bg-structure px-4 py-3 font-mono text-mono tracking-wider [overflow-wrap:anywhere] text-texte-1"
            >
              {cle.manual_key}
            </code>
          </div>
        </section>

        <form noValidate onSubmit={soumettre} className="flex flex-col gap-5">
          <h2 className="text-title font-semibold text-texte-1">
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
            <Alerte ton="danger" titre={banniere.titre}>
              {banniere.description}
            </Alerte>
          ) : null}

          <ChampCode
            id="code-confirmation-mfa"
            valeur={code}
            erreur={erreurCode ?? undefined}
            disabled={enEnvoi}
            onChange={(valeur) => {
              setCode(valeur);
              if (erreurCode) setErreurCode(null);
              if (banniere) setBanniere(null);
            }}
          />

          <BoutonEtape
            type="submit"
            loading={enEnvoi}
            loadingText="Activation en cours…"
            className="mt-2 h-auto min-h-13 py-3 whitespace-normal md:h-auto md:min-h-13 pointer-coarse:h-auto pointer-coarse:min-h-13"
          >
            Activer l&apos;authentification multifacteur
          </BoutonEtape>
        </form>
        {dialogueIdentite}
      </div>
    );
  }

  // Phase « codes » : affichage unique des codes de secours.
  const { confirmation } = etat;
  const compte = email ?? confirmation.session?.email ?? "votre compte";

  return (
    <div className="flex flex-col gap-6">
      <Issue
        slot="codes-secours-affiches"
        issue={{
          ton: "succes",
          titre: "Authentification multifacteur activée.",
          description:
            "Conservez ces codes de secours hors ligne : ils permettent de vous connecter si vous perdez votre application.",
        }}
      />

      <Alerte
        ton="attention"
        titre="Ces codes ne seront plus affichés après avoir quitté cet écran."
      >
        Chaque code ne peut être utilisé qu&apos;une seule fois.
      </Alerte>

      <ul
        aria-label="Codes de secours"
        className="grid grid-cols-1 gap-x-6 gap-y-2 rounded-xl bg-beurre p-5 text-encre-beurre sm:grid-cols-2"
      >
        {confirmation.recovery_codes.map((valeur) => (
          <li key={valeur}>
            <code className="font-mono text-body font-semibold">{valeur}</code>
          </li>
        ))}
      </ul>

      <div className="flex flex-col gap-3">
        <Button className={CLASSES_BOUTON} onClick={continuer}>
          J&apos;ai enregistré mes codes — continuer
        </Button>
        <Button
          variant="secondary"
          className={CLASSES_BOUTON}
          onClick={() => telechargerCodes(confirmation.recovery_codes, compte)}
        >
          <Download aria-hidden="true" className="size-5" />
          Télécharger les codes de secours
        </Button>
      </div>
    </div>
  );
}
