"use client";

import * as React from "react";
import Link from "next/link";
import qrcode from "qrcode-generator";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { BoutonEtape, CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { ChampCode } from "@/features/auth/champ-code";
import { CodesSecours } from "@/features/auth/codes-secours";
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
 * Avec `remplacement`, le même parcours remplace un second facteur déjà actif :
 * depuis une session, l'identité se confirme par un code, jamais par le mot de
 * passe seul ; avec `enrolement`, par le ticket qu'un lien du support vient de
 * donner. L'ancien second facteur sert jusqu'à la confirmation du nouveau.
 *
 * L'activation propose un code QR et la clé manuelle Base32, puis vérifie un
 * code à 6 chiffres. Les codes de secours sont générés et affichés une seule
 * fois ; ils peuvent être téléchargés dans un fichier texte local et ne sont
 * jamais conservés en clair côté serveur. Quitter l'écran avant la fin
 * n'active pas le MFA.
 */

/** Ticket court remis après le mot de passe. */
export type TicketEnrolement = {
  mfa_enrollment_ticket: string;
  email: string;
};

type Confirmation = {
  recovery_codes: string[];
  session?: SessionVerifiee;
};

type Etat =
  | { phase: "initialisation" }
  | { phase: "intro" }
  | { phase: "enrolement"; cle: EnrolementMfa }
  | { phase: "codes"; confirmation: Confirmation }
  | { phase: "codes_perdus" }
  | { phase: "deja_active" }
  | { phase: "rien_a_remplacer" }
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

const TITRE = "Authentification multifacteur";
const TITRE_REMPLACEMENT = "Remplacer votre second facteur";

const ENTETE = (
  <EnteteEtape titre={TITRE}>
    Renforcez la sécurité de votre compte avec une application
    d&apos;authentification.
  </EnteteEtape>
);

const ENTETE_REMPLACEMENT = (
  <EnteteEtape titre={TITRE_REMPLACEMENT}>
    Nouveau téléphone, ou téléphone perdu : préparez celui qui le remplace.
  </EnteteEtape>
);

function genererSvgQr(uri: string): string {
  const qr = qrcode(0, "M");
  qr.addData(uri);
  qr.make();
  return qr.createSvgTag({ cellSize: 4, margin: 4, scalable: true });
}

export function ConfigurationMfa({
  remplacement = false,
  enrolement,
}: {
  remplacement?: boolean;
  enrolement?: TicketEnrolement;
}) {
  const entete = remplacement ? ENTETE_REMPLACEMENT : ENTETE;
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
  // Une confirmation est restée sans réponse : le serveur l'a peut-être faite.
  const sansReponseRef = React.useRef(false);

  const initialiser = React.useCallback(async () => {
    setEtat({ phase: "initialisation" });
    // Un ticket laissé par une connexion active un second facteur, il n'en
    // remplace aucun.
    const remis = remplacement ? enrolement : lireEnrolementMfa();
    if (remis) {
      setTicket(remis.mfa_enrollment_ticket);
      setEmail(remis.email);
      setEtat({ phase: "intro" });
      return;
    }
    const resultat = await chargerEtatMfa();
    if (resultat.ok) {
      const actif = resultat.donnees.mfa_enabled;
      setEtat({
        phase:
          actif === remplacement
            ? "intro"
            : actif
              ? "deja_active"
              : "rien_a_remplacer",
      });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", ...SESSION_INVALIDE });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, [remplacement, enrolement]);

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

    const resultat = await demarrerEnrolementMfa(
      ticket ?? undefined,
      remplacement,
    );
    enCoursRef.current = false;
    setEnEnvoi(false);

    if (resultat.ok) {
      sansReponseRef.current = false;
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
    const resultat = await confirmerEnrolementMfa(
      valeur,
      ticket ?? undefined,
      remplacement,
    );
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
    // Ce refus dit alors que la première demande avait abouti : l'ancien second
    // facteur ne sert plus, et personne n'a vu les nouveaux codes de secours.
    if (
      sansReponseRef.current &&
      resultat.code ===
        (remplacement ? "MFA_ENROLLMENT_NOT_FOUND" : "MFA_ALREADY_ENABLED")
    ) {
      effacerEnrolementMfa();
      setEtat({ phase: "codes_perdus" });
      return;
    }
    if (remplacement && resultat.code === "MFA_ENROLLMENT_NOT_FOUND") {
      setCode("");
      setBanniere({
        titre: "Trop de temps est passé : recommencez.",
        description: "Votre second facteur actuel sert toujours.",
      });
      setEtat({ phase: "intro" });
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
    if (
      resultat.code === "TOO_MANY_ATTEMPTS" ||
      resultat.code === "TOO_MANY_REQUESTS"
    ) {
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
    sansReponseRef.current = resultat.code !== "MFA_ENROLLMENT_FAILED";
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
    if (ticket) {
      // Une connexion, ou un lien du support, qui n'ouvre pas de session : l'école est
      // fermée. Se reconnecter mène son propriétaire aux données de l'école.
      naviguerVers("/connexion");
      return;
    }
    naviguerVers(remplacement ? "/compte" : "/espace");
  }

  // L'étape interrompue reprend seule ; un code déjà saisi est conservé.
  const dialogueIdentite = (
    <StepUpDialog
      open={identiteAConfirmer}
      onOpenChange={setIdentiteAConfirmer}
      action={remplacement ? "mfa.replace" : "mfa.enroll"}
      description="Pour protéger votre compte, confirmez que c'est bien vous."
      {...(remplacement ? { codeSeul: true } : { motDePasseSeul: true })}
      onVerified={() => {
        void (etat.phase === "intro" ? demarrer() : confirmer());
      }}
    />
  );

  if (etat.phase === "initialisation") {
    return (
      <div className="flex flex-col gap-8">
        {entete}
        <EnCours>Chargement de la configuration…</EnCours>
      </div>
    );
  }

  if (etat.phase === "panne") {
    return (
      <div className="flex flex-col gap-8">
        {entete}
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
        <Button asChild variant="secondary" className={CLASSES_BOUTON}>
          <Link href="/mfa/remplacement">Remplacer mon second facteur</Link>
        </Button>
      </Issue>
    );
  }

  if (etat.phase === "codes_perdus") {
    return (
      <Issue
        slot="codes-secours-perdus"
        issue={{
          ton: "info",
          titre: remplacement
            ? "Votre nouveau second facteur sert sans doute déjà."
            : "Votre second facteur est actif.",
          description: remplacement
            ? "La réponse s'est perdue en route. Gardez l'ancien et le nouveau dans votre application. Reconnectez-vous avec le nouveau, puis créez dix nouveaux codes de secours dans « Mon compte »."
            : "Ses codes de secours se sont perdus en route. Reconnectez-vous avec votre application, puis créez dix nouveaux codes de secours dans « Mon compte ».",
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

  if (etat.phase === "rien_a_remplacer") {
    return (
      <Issue
        slot="mfa-rien-a-remplacer"
        issue={{
          ton: "info",
          titre: "Aucun second facteur n'est actif sur ce compte.",
          description: "Il n'y a rien à remplacer : vous pouvez en activer un.",
        }}
      >
        <Button asChild className={CLASSES_BOUTON}>
          <Link href="/mfa/configuration">Activer un second facteur</Link>
        </Button>
        <Button asChild variant="secondary" className={CLASSES_BOUTON}>
          <Link href="/compte">Retour à mon compte</Link>
        </Button>
      </Issue>
    );
  }

  if (etat.phase === "intro") {
    return (
      <div className="flex flex-col gap-8">
        {entete}

        {banniere ? (
          <Alerte ton="attention" titre={banniere.titre}>
            {banniere.description}
          </Alerte>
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

        <div className="flex flex-col gap-4 text-body text-texte-1">
          {email ? (
            <p className="text-small break-words text-texte-2">
              Compte :{" "}
              <span className="font-semibold text-texte-1">{email}</span>
            </p>
          ) : null}
          {remplacement ? (
            <p>
              Votre second facteur actuel sert tant que le nouveau n&apos;est
              pas confirmé. Ensuite, ses codes de secours ne vaudront plus rien,
              vous en recevrez dix nouveaux, et vos autres appareils seront
              déconnectés.
            </p>
          ) : (
            <p>
              Vous allez activer l&apos;authentification multifacteur : à chaque
              connexion, un code à 6 chiffres généré par une application
              d&apos;authentification sera demandé en plus de votre mot de
              passe.
            </p>
          )}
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
          {remplacement
            ? "Préparer le nouveau second facteur"
            : "Configurer l'authentification multifacteur"}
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
        <EnteteEtape titre={remplacement ? TITRE_REMPLACEMENT : TITRE} />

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
              className="aspect-square w-full max-w-52 rounded-lg bg-papier p-2 [&_svg]:size-full"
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
            loadingText={
              remplacement ? "Remplacement en cours…" : "Activation en cours…"
            }
            className="mt-2 h-auto min-h-13 py-3 whitespace-normal md:h-auto md:min-h-13 pointer-coarse:h-auto pointer-coarse:min-h-13"
          >
            {remplacement
              ? "Remplacer mon second facteur"
              : "Activer l'authentification multifacteur"}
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
          titre: remplacement
            ? "Votre second facteur est remplacé."
            : "Authentification multifacteur activée.",
          description: remplacement
            ? "L'ancien ne sert plus et vos autres appareils sont déconnectés. Conservez ces nouveaux codes de secours hors ligne."
            : "Conservez ces codes de secours hors ligne : ils permettent de vous connecter si vous perdez votre application.",
        }}
      />
      <CodesSecours
        codes={confirmation.recovery_codes}
        compte={compte}
        libelleSuite="J'ai enregistré mes codes — continuer"
        surSuite={continuer}
      />
    </div>
  );
}
