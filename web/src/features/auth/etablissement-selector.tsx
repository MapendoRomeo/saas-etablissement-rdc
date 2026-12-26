"use client";

import * as React from "react";
import { ArrowRight, Check, Loader2 } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { APLATS, aplatDe, type Aplat } from "@/components/patterns/aplats";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import { CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { MiniCahier } from "@/features/auth/dessins";
import { EnCours } from "@/features/auth/en-cours";
import { Issue } from "@/features/auth/issue";
import {
  chargerSession,
  deconnecter,
  selectionnerEtablissement,
  type AppartenanceActive,
  type SessionCourante,
} from "@/lib/api/auth";
import { momentEnPhrase } from "@/features/compte/moments";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  effacerSelection,
  lireSelection,
  type SelectionEnAttente,
} from "@/lib/auth/selection";
import { naviguerVers } from "@/lib/navigation";
import { cn } from "@/lib/utils";

/**
 * Choix et bascule d'établissement (US-02-04, UX-AUTH-02, UC-AUTH-005).
 *
 * Deux modes :
 * - sélection (plusieurs appartenances, ticket court en `sessionStorage`) :
 *   la carte choisie est échangée via le BFF contre une session scopée sur le
 *   tenant, l'appartenance étant revérifiée côté serveur ;
 * - bascule (session déjà ouverte) : la session courante est lue côté serveur,
 *   le changement exige une confirmation explicite, l'ancienne session est
 *   révoquée par l'API puis la nouvelle est ouverte.
 *
 * Chaque école dit ce que la personne y est et quand elle l'a ouverte ; l'API met la
 * dernière ouverte en tête, quel que soit l'appareil : c'est elle qui est proposée.
 *
 * Avant chaque navigation pleine page, les caches locaux sont purgés : aucune
 * donnée de l'ancien établissement ne subsiste en mémoire. Un tenant non
 * autorisé est refusé (403) sans quitter l'écran ; un ticket expiré ou une
 * session invalide ramène à la connexion.
 */

type EtatExpiree = {
  titre: string;
  description: string;
};

type Etat =
  | { phase: "initialisation" }
  | { phase: "selection"; selection: SelectionEnAttente }
  | { phase: "bascule"; session: SessionCourante }
  | { phase: "expiree"; issue: EtatExpiree }
  | { phase: "panne"; requestId?: string };

const ISSUE_SELECTION_EXPIREE: EtatExpiree = {
  titre: "Votre sélection a expiré.",
  description:
    "Reconnectez-vous pour choisir à nouveau l'établissement dans lequel travailler.",
};

const ISSUE_SESSION_INVALIDE: EtatExpiree = {
  titre: "Votre session n'est pas valide.",
  description:
    "Connectez-vous à nouveau pour choisir l'établissement dans lequel travailler.",
};

const MESSAGE_NON_AUTORISE =
  "Vous n'êtes pas autorisé à accéder à cet établissement.";

type PanneAction = {
  appartenance: AppartenanceActive;
  requestId?: string;
};

const TEINTES = Object.keys(APLATS) as Aplat[];

/** La couleur de chaque école vient de son nom ; déjà prise dans la liste, elle
 * laisse la place à la première libre, pour qu'on les distingue d'un regard. */
function teintesDistinctes(noms: string[]): Aplat[] {
  const prises = new Set<Aplat>();
  return noms.map((nom) => {
    const sienne = aplatDe(nom);
    const teinte = prises.has(sienne)
      ? (TEINTES.find((autre) => !prises.has(autre)) ?? sienne)
      : sienne;
    prises.add(teinte);
    return teinte;
  });
}

type CarteEtablissementProps = {
  appartenance: AppartenanceActive;
  teinte: Aplat;
  courant?: boolean;
  /** La dernière école ouverte : Entrée la rouvre. */
  proposee?: boolean;
  enCours?: boolean;
  desactive: boolean;
  libelleAction: string;
  onChoisir: () => void;
};

/** « Directeur, Enseignant » ; `null` si l'API n'en dit rien. */
function fonctionDans({ is_owner, roles }: AppartenanceActive): string | null {
  const noms = [...(is_owner ? ["Propriétaire"] : []), ...(roles ?? [])];
  if (noms.length > 0) return noms.join(", ");
  return roles ? "Aucun rôle" : null;
}

function CarteEtablissement({
  appartenance,
  teinte,
  courant = false,
  proposee = false,
  enCours = false,
  desactive,
  libelleAction,
  onChoisir,
}: CarteEtablissementProps) {
  const Signe = enCours ? Loader2 : courant ? Check : ArrowRight;
  const fonction = fonctionDans(appartenance);
  const { last_opened_at: ouverture } = appartenance;
  return (
    <li>
      <button
        type="button"
        data-slot="carte-etablissement"
        autoFocus={proposee}
        aria-current={courant ? "true" : undefined}
        aria-busy={enCours || undefined}
        disabled={courant || desactive || enCours}
        onClick={onChoisir}
        className={cn(
          "group/ecole flex w-full items-center gap-4 rounded-lg p-3 text-left transition-colors",
          courant ? "bg-selection" : "enabled:hover:bg-survol",
          "disabled:cursor-not-allowed",
          desactive && !enCours && !courant && "opacity-50",
        )}
      >
        <MiniCahier teinte={teinte} />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="text-headline font-semibold text-balance break-words text-texte-1">
            {appartenance.tenant_name}
          </span>
          {courant ? (
            <span className="text-small font-semibold text-sur-selection">
              Établissement actuel
            </span>
          ) : null}
          {fonction ? (
            <span className="text-small break-words text-texte-2">
              {fonction}
            </span>
          ) : null}
          {/* La même information pour qui voit et pour qui écoute l'écran. */}
          <span className="text-small text-texte-2">
            {enCours
              ? "Ouverture en cours…"
              : ouverture && !courant
                ? `${proposee ? "Votre dernière école, ouverte" : "Ouverte"} ${momentEnPhrase(ouverture)}`
                : libelleAction}
          </span>
        </span>
        <span
          aria-hidden="true"
          className={cn(
            "inline-flex size-10 shrink-0 items-center justify-center rounded-full transition-[transform,background-color,color] duration-200 ease-out",
            courant
              ? "text-sur-selection"
              : "bg-survol text-texte-1 group-enabled/ecole:group-hover/ecole:translate-x-0.5 group-enabled/ecole:group-hover/ecole:bg-bouton group-enabled/ecole:group-hover/ecole:text-sur-bouton",
          )}
        >
          <Signe className={cn("size-5", enCours && "animate-spin")} />
        </span>
      </button>
    </li>
  );
}

const ENTETE = (
  <EnteteEtape titre="Choisissez votre établissement">
    Sélectionnez l&apos;établissement dans lequel vous souhaitez travailler.
  </EnteteEtape>
);

export function EtablissementSelector() {
  // Le rendu initial est identique côté serveur et client ; la sélection
  // courte en sessionStorage (si valide et non expirée) détermine le mode
  // après le montage, sinon la session courante est vérifiée.
  const [etat, setEtat] = React.useState<Etat>({ phase: "initialisation" });
  const [cibleEnCours, setCibleEnCours] = React.useState<string | null>(null);
  const [enDeconnexion, setEnDeconnexion] = React.useState(false);
  const [alerte, setAlerte] = React.useState<string | null>(null);
  const [panneAction, setPanneAction] = React.useState<PanneAction | null>(
    null,
  );
  const [dialogueCible, setDialogueCible] =
    React.useState<AppartenanceActive | null>(null);
  const lanceRef = React.useRef(false);

  const verifierSession = React.useCallback(async () => {
    setEtat({ phase: "initialisation" });
    setAlerte(null);
    setPanneAction(null);

    const resultat = await chargerSession();
    if (resultat.ok) {
      setEtat({ phase: "bascule", session: resultat.donnees });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", issue: ISSUE_SESSION_INVALIDE });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  const initialiser = React.useCallback(async () => {
    const selection = lireSelection();
    if (selection) {
      setEtat({ phase: "selection", selection });
      return;
    }
    await verifierSession();
  }, [verifierSession]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void initialiser();
  }, [initialiser]);

  async function choisir(
    appartenance: AppartenanceActive,
    selectionTicket?: string,
  ) {
    if (cibleEnCours !== null || enDeconnexion) return;
    setAlerte(null);
    setPanneAction(null);
    setCibleEnCours(appartenance.tenant_id);

    const resultat = await selectionnerEtablissement(
      appartenance.tenant_id,
      selectionTicket,
    );

    if (resultat.ok) {
      // Purge puis rechargement complet : les données du nouvel établissement
      // sont rechargées sans aucun état résiduel de l'ancien.
      setDialogueCible(null);
      purgerCachesLocaux();
      naviguerVers("/espace");
      return;
    }

    setCibleEnCours(null);
    setDialogueCible(null);

    if (resultat.code === "TENANT_NOT_AUTHORIZED") {
      setAlerte(MESSAGE_NON_AUTORISE);
      return;
    }

    if (resultat.code === "SELECTION_TICKET_INVALID") {
      effacerSelection();
      setEtat({ phase: "expiree", issue: ISSUE_SELECTION_EXPIREE });
      return;
    }

    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", issue: ISSUE_SESSION_INVALIDE });
      return;
    }

    if (resultat.code === "VALIDATION_ERROR") {
      setAlerte("Vérifiez l'établissement choisi et réessayez.");
      return;
    }

    setPanneAction({ appartenance, requestId: resultat.requestId });
  }

  async function seDeconnecter() {
    if (enDeconnexion || cibleEnCours !== null) return;
    setEnDeconnexion(true);
    try {
      await deconnecter();
    } finally {
      purgerCachesLocaux();
      naviguerVers("/connexion");
    }
  }

  if (etat.phase === "initialisation") {
    return (
      <div className="flex flex-col gap-8">
        {ENTETE}
        <EnCours>Chargement de votre espace…</EnCours>
      </div>
    );
  }

  if (etat.phase === "panne") {
    return (
      <div className="flex flex-col gap-8">
        {ENTETE}
        <ErrorState
          description="Le chargement de vos établissements n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void verifierSession();
          }}
        />
      </div>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <Issue slot="issue-expiree" issue={{ ton: "erreur", ...etat.issue }}>
        <Button
          className={CLASSES_BOUTON}
          onClick={() => naviguerVers("/connexion")}
        >
          Se reconnecter
        </Button>
      </Issue>
    );
  }

  const occupe = cibleEnCours !== null || enDeconnexion;
  const appartenances =
    etat.phase === "selection"
      ? etat.selection.memberships
      : etat.session.memberships;
  const email =
    etat.phase === "selection" ? etat.selection.email : etat.session.email;
  const ticket =
    etat.phase === "selection" ? etat.selection.selection_ticket : undefined;
  const courantId =
    etat.phase === "bascule" ? etat.session.tenant.tenant_id : null;
  const ouvertes = appartenances.filter(({ last_opened_at }) => last_opened_at);
  const derniere =
    etat.phase === "selection" ? (ouvertes[0]?.tenant_id ?? null) : null;
  const teintes = teintesDistinctes(
    appartenances.map((appartenance) => appartenance.tenant_name),
  );

  return (
    <div className="flex flex-col gap-6">
      {ENTETE}

      <p className="text-small break-words text-texte-2">
        Connecté en tant que{" "}
        <span className="font-semibold text-texte-1">{email}</span>
      </p>

      {alerte ? <Alerte ton="danger" titre={alerte} /> : null}

      {panneAction ? (
        <ErrorState
          description="Le choix n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={panneAction.requestId}
          onRetry={() => {
            const cible = panneAction.appartenance;
            setPanneAction(null);
            void choisir(cible, ticket);
          }}
        />
      ) : null}

      <ul
        className="-mx-3 flex flex-col gap-1"
        aria-label="Établissements accessibles"
      >
        {appartenances.map((appartenance, rang) => {
          const courant = appartenance.tenant_id === courantId;
          const enCours = cibleEnCours === appartenance.tenant_id;
          const libelleAction = courant
            ? "Vous travaillez dans cet établissement."
            : etat.phase === "bascule"
              ? "Basculer vers cet établissement"
              : "Choisir cet établissement";

          return (
            <CarteEtablissement
              key={appartenance.membership_id}
              appartenance={appartenance}
              teinte={teintes[rang]!}
              courant={courant}
              proposee={appartenance.tenant_id === derniere}
              enCours={enCours}
              desactive={occupe}
              libelleAction={libelleAction}
              onChoisir={() => {
                if (etat.phase === "selection") {
                  void choisir(appartenance, etat.selection.selection_ticket);
                } else if (!courant) {
                  setAlerte(null);
                  setPanneAction(null);
                  setDialogueCible(appartenance);
                }
              }}
            />
          );
        })}
      </ul>

      {etat.phase === "bascule" && appartenances.length <= 1 ? (
        <p className="text-small text-texte-2">
          Vous n&apos;êtes rattaché qu&apos;à cet établissement.
        </p>
      ) : null}

      <div>
        <Button
          variant="secondary"
          loading={enDeconnexion}
          loadingText="Déconnexion…"
          disabled={cibleEnCours !== null}
          onClick={() => {
            void seDeconnecter();
          }}
        >
          Se déconnecter
        </Button>
      </div>

      {etat.phase === "bascule" ? (
        <ConfirmDialog
          open={dialogueCible !== null}
          onOpenChange={(ouvert) => {
            if (!ouvert && cibleEnCours === null) {
              setDialogueCible(null);
            }
          }}
          title="Changer d'établissement ?"
          description={
            <>
              <p>
                Vous allez quitter « {etat.session.tenant.tenant_name} » pour
                travailler dans « {dialogueCible?.tenant_name ?? ""} ».
              </p>
              <p>
                La session en cours sera fermée et les données locales de
                l&apos;ancien établissement seront effacées puis rechargées.
              </p>
            </>
          }
          confirmLabel="Changer d'établissement"
          loadingLabel="Changement en cours…"
          loading={cibleEnCours !== null}
          onConfirm={() => {
            if (dialogueCible) {
              void choisir(dialogueCible);
            }
          }}
        />
      ) : null}
    </div>
  );
}
