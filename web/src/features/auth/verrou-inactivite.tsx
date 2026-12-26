"use client";

import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { LockKeyhole } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ContenuModal } from "@/components/ui/dialog";
import { ChampMotDePasse } from "@/features/auth/champ-mot-de-passe";
import { deconnecter, demanderStepUp } from "@/lib/api/auth";
import {
  CODE_SESSION_INVALIDE,
  EVENEMENT_SESSION_EXPIREE,
} from "@/lib/api/client";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import { naviguerVers } from "@/lib/navigation";
import {
  estInactif,
  identiteProuvee,
  noterGeste,
} from "@/lib/session/inactivite";
import { nomAffiche, type Session } from "@/lib/session/types";

/**
 * Écran de verrouillage après inactivité, pour les rôles sensibles (UX § 15.2).
 *
 * Après trente minutes sans geste, dans aucun onglet, l'écran se couvre et demande le
 * mot de passe. La page reste ouverte dessous, avec tout ce qui y était saisi. Une fois
 * le mot de passe accepté, la session est relue : si une autre personne s'est connectée
 * entre-temps, on repart de l'accueil au lieu de lui montrer le travail d'une autre.
 */

const VERIFICATION_MS = 15_000;
const GESTES = ["pointerdown", "pointermove", "keydown", "wheel", "touchstart"];

function messageEchec(code: string, attente?: number): string {
  if (code === "STEP_UP_FAILED") return "Ce mot de passe n'est pas le bon.";
  if (code === "TOO_MANY_ATTEMPTS") {
    const minutes = Math.max(1, Math.ceil((attente ?? 60) / 60));
    return `Trop d'essais. Recommencez dans ${minutes} minute${minutes > 1 ? "s" : ""}.`;
  }
  if (code === "NETWORK_ERROR") {
    return "Pas de réseau. Vérifiez votre connexion, puis recommencez.";
  }
  return "La vérification n'a pas pu se faire. Recommencez dans un instant.";
}

export function VerrouInactivite({
  session,
  surVerification,
  children,
}: {
  session: Session;
  /** Relit la session ; `true` si c'est toujours la même personne dans la même école. */
  surVerification: () => Promise<boolean>;
  /** Fenêtre de la session éteinte, seule à passer par-dessus le verrou. */
  children?: React.ReactNode;
}) {
  const userId = session.user.id;
  const [couvert, setCouvert] = React.useState(() => estInactif(userId));

  React.useEffect(() => {
    // Un geste qui arrive trop tard couvre l'écran au lieu de le prolonger : au réveil
    // d'un ordinateur, aucune minuterie n'a tourné.
    const geste = () => setCouvert(noterGeste(userId));
    const relire = () => setCouvert(estInactif(userId));
    for (const nom of GESTES) {
      window.addEventListener(nom, geste, { capture: true, passive: true });
    }
    // L'autre onglet a été déverrouillé, ou celui-ci revient au premier plan.
    window.addEventListener("storage", relire);
    document.addEventListener("visibilitychange", relire);
    const minuterie = setInterval(relire, VERIFICATION_MS);
    return () => {
      for (const nom of GESTES) {
        window.removeEventListener(nom, geste, { capture: true });
      }
      window.removeEventListener("storage", relire);
      document.removeEventListener("visibilitychange", relire);
      clearInterval(minuterie);
    };
  }, [userId]);

  return (
    <>
      <DialogPrimitive.Root open={couvert}>
        <DialogPrimitive.Portal>
          <ContenuModal
            data-slot="verrou-inactivite"
            aria-describedby="verrou-explication"
            onEscapeKeyDown={(evenement) => evenement.preventDefault()}
            onInteractOutside={(evenement) => evenement.preventDefault()}
            // « Ctrl+K » ouvrirait la recherche sous le verrou, qui ne répondrait plus.
            onKeyDown={(evenement) => evenement.stopPropagation()}
            className="fixed inset-0 z-60 flex overflow-y-auto bg-fond p-5 text-texte-1 outline-none"
          >
            <FormulaireVerrou
              session={session}
              surOuverture={async () => {
                if (!(await surVerification())) return false;
                identiteProuvee(userId);
                setCouvert(false);
                return true;
              }}
            />
            {/* Seule la dernière fenêtre ouverte répond : placée dans le verrou, celle-ci
                s'ouvre après lui, même quand la session s'est éteinte la première. */}
            {children}
          </ContenuModal>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
      {couvert ? null : children}
    </>
  );
}

function FormulaireVerrou({
  session,
  surOuverture,
}: {
  session: Session;
  /** `false` si la session n'a pas pu être relue. */
  surOuverture: () => Promise<boolean>;
}) {
  const [motDePasse, setMotDePasse] = React.useState("");
  const [erreur, setErreur] = React.useState<string>();
  const [enCours, setEnCours] = React.useState<"verification" | "sortie">();

  async function deverrouiller(evenement: React.FormEvent) {
    evenement.preventDefault();
    if (enCours) return;
    if (motDePasse === "") {
      setErreur("Saisissez votre mot de passe.");
      return;
    }
    setEnCours("verification");
    setErreur(undefined);
    const resultat = await demanderStepUp(
      { password: motDePasse },
      "session.unlock",
    );
    setMotDePasse("");
    if (resultat.ok) {
      if (!(await surOuverture())) setErreur(messageEchec("NETWORK_ERROR"));
    } else if (resultat.code === CODE_SESSION_INVALIDE) {
      // Session éteinte pendant la pause : le dialogue habituel propose un nouvel
      // onglet, et la saisie attend toujours ici.
      window.dispatchEvent(new Event(EVENEMENT_SESSION_EXPIREE));
    } else setErreur(messageEchec(resultat.code, resultat.retryAfterSeconds));
    setEnCours(undefined);
  }

  async function quitter() {
    setEnCours("sortie");
    await deconnecter();
    purgerCachesLocaux();
    naviguerVers("/connexion");
  }

  return (
    <form
      noValidate
      onSubmit={(evenement) => {
        void deverrouiller(evenement);
      }}
      className="m-auto flex w-full max-w-100 flex-col gap-6"
    >
      <div className="flex flex-col gap-3">
        <LockKeyhole
          aria-hidden="true"
          strokeWidth={1.75}
          className="size-8 text-texte-2"
        />
        <DialogPrimitive.Title className="text-heading font-semibold text-balance">
          Écran verrouillé
        </DialogPrimitive.Title>
        <p id="verrou-explication" className="text-body text-texte-2">
          Personne n&apos;a rien touché depuis trente minutes. Votre travail vous
          attend : rien n&apos;est perdu.
        </p>
        <p className="text-small break-words text-texte-2">
          <span className="font-semibold text-texte-1">
            {nomAffiche(session)}
          </span>{" "}
          · {session.tenant.name}
        </p>
      </div>
      {/* Pour que le gestionnaire de mots de passe retrouve le bon compte. */}
      <input
        type="text"
        name="username"
        autoComplete="username"
        value={session.user.email}
        readOnly
        hidden
      />
      <ChampMotDePasse
        id="verrou-mot-de-passe"
        label="Mot de passe"
        autoComplete="current-password"
        valeur={motDePasse}
        onChange={(valeur) => {
          setMotDePasse(valeur);
          setErreur(undefined);
        }}
        erreur={erreur}
        disabled={enCours !== undefined}
      />
      <div className="flex flex-col gap-2">
        <Button
          type="submit"
          size="lg"
          loading={enCours === "verification"}
          loadingText="Vérification…"
          disabled={enCours === "sortie"}
        >
          Déverrouiller
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="lg"
          loading={enCours === "sortie"}
          loadingText="Déconnexion…"
          disabled={enCours === "verification"}
          onClick={() => {
            void quitter();
          }}
        >
          Se déconnecter
        </Button>
        <p className="text-caption text-texte-2">
          Se déconnecter efface ce qui n&apos;était pas enregistré.
        </p>
      </div>
    </form>
  );
}
