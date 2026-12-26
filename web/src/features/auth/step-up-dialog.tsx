"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { AideCodesPerdus } from "@/features/auth/aide-codes-perdus";
import { demanderStepUp, type MoyenStepUp } from "@/lib/api/auth";

/**
 * Dialogue modal de réauthentification pour action sensible — step-up
 * (US-02-08, UX-AUTH-09, FR-AUTH-006).
 *
 * Composant réutilisable destiné aux actions critiques (annulation de
 * facture, modification de notes, etc.) : le serveur exige un jeton de
 * step-up court (5 minutes) lié à la session, à l'utilisateur et à
 * l'établissement, transmis aux futurs relais d'actions sensibles via l'en-tête
 * `x-step-up-token` (le BFF conserve le jeton dans un cookie `HttpOnly`).
 *
 * L'utilisateur confirme son identité par son mot de passe (méthode par
 * défaut) ou, si le MFA est actif, par un code à 6 chiffres ou un code de
 * secours. Un échec affiche un message générique ; la limitation progressive
 * (429) affiche le délai `Retry-After` ; aucune saisie n'est journalisée ni
 * conservée après la fermeture.
 */

type Mode = "password" | "totp" | "recovery";

export type StepUpDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Titre du dialogue (défaut : confirmation d'identité générique). */
  titre?: string;
  /** Texte explicatif sous le titre. */
  description?: string;
  /** Identifiant d'action transmis à l'audit (ex. « factures.annuler »). */
  action?: string;
  /** Le compte n'a pas encore de second facteur : aucun code n'est proposé. */
  motDePasseSeul?: boolean;
  /** Ce geste touche au second facteur : le mot de passe ne suffit pas. */
  codeSeul?: boolean;
  /** Appelé après une réauthentification acceptée (le dialogue est fermé). */
  onVerified: () => void;
};

type Banniere = {
  titre: string;
  description?: string;
};

const TITRE_DEFAUT = "Confirmer votre identité";
const DESCRIPTION_DEFAUT =
  "Pour votre sécurité, confirmez à nouveau votre identité avant de poursuivre cette action sensible.";

export function StepUpDialog({
  open,
  onOpenChange,
  titre = TITRE_DEFAUT,
  description = DESCRIPTION_DEFAUT,
  action,
  motDePasseSeul = false,
  codeSeul = false,
  onVerified,
}: StepUpDialogProps) {
  const enEnvoiRef = React.useRef(false);

  return (
    <Dialog
      open={open}
      onOpenChange={(prochain) => {
        if (enEnvoiRef.current) return;
        onOpenChange(prochain);
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{titre}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <FormulaireStepUp
          action={action}
          motDePasseSeul={motDePasseSeul}
          codeSeul={codeSeul}
          enEnvoiRef={enEnvoiRef}
          onFermer={() => onOpenChange(false)}
          onReussi={() => {
            onOpenChange(false);
            onVerified();
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

function FormulaireStepUp({
  action,
  motDePasseSeul,
  codeSeul,
  enEnvoiRef,
  onFermer,
  onReussi,
}: {
  action?: string;
  motDePasseSeul: boolean;
  codeSeul: boolean;
  enEnvoiRef: { current: boolean };
  onFermer: () => void;
  onReussi: () => void;
}) {
  const [mode, setMode] = React.useState<Mode>(codeSeul ? "totp" : "password");
  const [saisie, setSaisie] = React.useState("");
  const [erreurChamp, setErreurChamp] = React.useState<string | null>(null);
  const [banniere, setBanniere] = React.useState<Banniere | null>(null);
  const [panne, setPanne] = React.useState<{ requestId?: string } | null>(
    null,
  );
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const enCoursRef = React.useRef(false);

  function changerMode(prochain: Mode) {
    setMode(prochain);
    setSaisie("");
    setErreurChamp(null);
    setBanniere(null);
    setPanne(null);
  }

  async function envoyer() {
    if (enCoursRef.current) return;
    setBanniere(null);
    setPanne(null);
    setErreurChamp(null);

    const valeur = mode === "password" ? saisie : saisie.trim();
    if (valeur === "") {
      setErreurChamp(
        mode === "password"
          ? "Le mot de passe est obligatoire."
          : mode === "totp"
            ? "Le code de vérification est obligatoire."
            : "Le code de secours est obligatoire.",
      );
      return;
    }
    if (mode === "totp" && !/^\d{6}$/.test(valeur)) {
      setErreurChamp("Le code de vérification doit comporter 6 chiffres.");
      return;
    }

    const moyen: MoyenStepUp =
      mode === "password"
        ? { password: valeur }
        : mode === "totp"
          ? { code: valeur }
          : { recovery_code: valeur };

    enCoursRef.current = true;
    enEnvoiRef.current = true;
    setEnEnvoi(true);
    const resultat = await demanderStepUp(moyen, action);
    enCoursRef.current = false;
    enEnvoiRef.current = false;
    setEnEnvoi(false);

    if (resultat.ok) {
      setSaisie("");
      onReussi();
      return;
    }

    if (resultat.code === "STEP_UP_FAILED") {
      setBanniere({
        titre: "Réauthentification refusée.",
        description: "Vérifiez les informations saisies et réessayez.",
      });
      return;
    }

    if (codeSeul && resultat.code === "MFA_FIRST_LOGIN_REQUIRED") {
      setBanniere({
        titre: "Votre second facteur n'a pas encore servi à vous connecter.",
        description:
          "Déconnectez-vous, reconnectez-vous avec lui, puis recommencez.",
      });
      return;
    }

    if (resultat.code === "MFA_NOT_ENABLED") {
      changerMode("password");
      setBanniere({
        titre:
          "L'authentification multifacteur n'est pas active sur ce compte.",
        description: "Confirmez avec votre mot de passe.",
      });
      return;
    }

    if (resultat.code === "MFA_FIRST_LOGIN_REQUIRED") {
      changerMode("password");
      setBanniere({
        titre:
          "Le code d'authentification servira ici après votre prochaine connexion.",
        description: "Confirmez avec votre mot de passe.",
      });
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
      setBanniere({
        titre: "Vérifiez les informations saisies et réessayez.",
      });
      return;
    }

    setPanne({ requestId: resultat.requestId });
  }

  function soumettre(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void envoyer();
  }

  const champId =
    mode === "password"
      ? "step-up-password"
      : mode === "totp"
        ? "step-up-code"
        : "step-up-recovery";
  const libelle =
    mode === "password"
      ? "Mot de passe"
      : mode === "totp"
        ? "Code à 6 chiffres"
        : "Code de secours";

  return (
    <form noValidate onSubmit={soumettre} className="flex flex-col gap-4">
          {panne ? (
            <ErrorState
              description="La vérification n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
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

          <FormField
            id={champId}
            label={libelle}
            required
            error={erreurChamp ?? undefined}
          >
            {(controlProps) => (
              <Input
                {...controlProps}
                type={mode === "password" ? "password" : "text"}
                name={champId}
                inputMode={mode === "totp" ? "numeric" : undefined}
                autoComplete={
                  mode === "password"
                    ? "current-password"
                    : mode === "totp"
                      ? "one-time-code"
                      : "off"
                }
                autoCapitalize="none"
                spellCheck={false}
                maxLength={
                  mode === "totp" ? 6 : mode === "recovery" ? 11 : undefined
                }
                value={saisie}
                onChange={(event) => {
                  setSaisie(event.target.value);
                  if (erreurChamp) setErreurChamp(null);
                  if (banniere) setBanniere(null);
                }}
                disabled={enEnvoi}
              />
            )}
          </FormField>

          {motDePasseSeul ? null : mode === "password" ? (
            <Button
              variant="ghost"
              size="sm"
              type="button"
              className="self-start"
              onClick={() => changerMode("totp")}
              disabled={enEnvoi}
            >
              Utiliser un code d&apos;authentification
            </Button>
          ) : (
            <div className="flex flex-wrap items-center gap-2">
              {codeSeul ? null : (
                <Button
                  variant="ghost"
                  size="sm"
                  type="button"
                  onClick={() => changerMode("password")}
                  disabled={enEnvoi}
                >
                  Utiliser mon mot de passe
                </Button>
              )}
              {codeSeul && mode === "recovery" ? (
                <Button
                  variant="ghost"
                  size="sm"
                  type="button"
                  onClick={() => changerMode("totp")}
                  disabled={enEnvoi}
                >
                  Utiliser un code à 6 chiffres
                </Button>
              ) : null}
              {mode === "totp" ? (
                <Button
                  variant="ghost"
                  size="sm"
                  type="button"
                  onClick={() => changerMode("recovery")}
                  disabled={enEnvoi}
                >
                  Utiliser un code de secours
                </Button>
              ) : null}
            </div>
          )}

          {codeSeul ? <AideCodesPerdus /> : null}

          <DialogFooter>
            <Button
              type="button"
              variant="secondary"
              onClick={onFermer}
              disabled={enEnvoi}
            >
              Annuler
            </Button>
            <Button
              type="submit"
              loading={enEnvoi}
              loadingText="Vérification…"
            >
              Confirmer
            </Button>
          </DialogFooter>
    </form>
  );
}
