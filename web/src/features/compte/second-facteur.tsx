"use client";

import * as React from "react";
import { ShieldCheck } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { CodesSecours } from "@/features/auth/codes-secours";
import { EnCours } from "@/features/auth/en-cours";
import { StepUpDialog } from "@/features/auth/step-up-dialog";
import {
  chargerEtatMfa,
  renouvelerCodesSecours,
  type EtatMfa,
} from "@/lib/api/auth";
import { naviguerVers } from "@/lib/navigation";

/** En dessous, il est temps d'en créer d'autres : on en perd vite deux. */
const SEUIL_CODES = 2;

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; mfa: EtatMfa }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

function phraseCodes(restants: number): string {
  if (restants === 0) return "Il ne vous reste aucun code de secours.";
  return `Il vous reste ${restants} ${restants > 1 ? "codes" : "code"} de secours.`;
}

/**
 * Second facteur du compte (US-02-08) : s'il est actif, combien de codes de
 * secours il reste, en créer dix nouveaux, ou le remplacer. Ces deux gestes se
 * confirment par un code : le mot de passe seul ne suffit pas.
 */
export function SecondFacteur({ compte }: { compte: string }) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [aConfirmer, setAConfirmer] = React.useState(false);
  const [enCours, setEnCours] = React.useState(false);
  const [codesPerdus, setCodesPerdus] = React.useState(false);
  const [codes, setCodes] = React.useState<string[] | null>(null);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    const resultat = await chargerEtatMfa();
    if (resultat.ok) setEtat({ phase: "pret", mfa: resultat.donnees });
    else if (resultat.code === "SESSION_INVALID") setEtat({ phase: "expiree" });
    else setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  async function renouveler() {
    setEnCours(true);
    setCodesPerdus(false);
    const resultat = await renouvelerCodesSecours();
    setEnCours(false);
    if (resultat.ok) {
      setCodes(resultat.codes);
      return;
    }
    if (resultat.code === "STEP_UP_REQUIRED") {
      setAConfirmer(true);
      return;
    }
    // Sans réponse, la demande a pu aboutir : rien n'est affirmé, et le compte se relit.
    setCodesPerdus(true);
    void charger();
  }

  // Les appareils connectés, juste après, proposent déjà de se reconnecter.
  if (etat.phase === "expiree") return null;

  return (
    <SectionPage
      titre="Second facteur"
      aide="Un code de votre téléphone, en plus de votre mot de passe."
    >
      {codesPerdus ? (
        <Alerte
          ton="danger"
          titre="Vos nouveaux codes n'ont pas pu s'afficher."
        >
          Ils existent peut-être déjà, et les anciens ne servent alors plus.
          Recommencez jusqu&apos;à voir dix nouveaux codes.
        </Alerte>
      ) : null}
      {etat.phase === "chargement" ? (
        <EnCours>Chargement de votre second facteur…</EnCours>
      ) : etat.phase === "panne" ? (
        <ErrorState
          description="L'état de votre second facteur n'a pas pu être lu. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            setEtat({ phase: "chargement" });
            void charger();
          }}
        />
      ) : etat.mfa.mfa_enabled ? (
        <>
          <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-body text-texte-1">
            <Statut ton="success" icone={ShieldCheck}>
              Actif
            </Statut>
            <span>{phraseCodes(etat.mfa.recovery_codes_remaining)}</span>
          </p>
          {etat.mfa.recovery_codes_remaining <= SEUIL_CODES ? (
            <Alerte ton="attention" titre="Créez dix nouveaux codes de secours.">
              Sans eux, un téléphone perdu vous empêcherait d&apos;entrer.
            </Alerte>
          ) : null}
          <div className="flex flex-wrap gap-3">
            <Button
              type="button"
              variant="secondary"
              loading={enCours}
              loadingText="Création…"
              onClick={() => {
                setCodesPerdus(false);
                setAConfirmer(true);
              }}
            >
              Créer dix nouveaux codes
            </Button>
            <Button
              type="button"
              variant="secondary"
              onClick={() => naviguerVers("/mfa/remplacement")}
            >
              Remplacer mon second facteur
            </Button>
          </div>
        </>
      ) : (
        <>
          <p className="max-w-texte text-body text-texte-1">
            {etat.mfa.mfa_required
              ? "Votre rôle l'exige : il vous sera demandé à votre prochaine connexion. Vous pouvez l'activer dès maintenant."
              : "Il n'est pas actif sur votre compte."}
          </p>
          <Button
            type="button"
            variant="secondary"
            className="self-start"
            onClick={() => naviguerVers("/mfa/configuration")}
          >
            Activer le second facteur
          </Button>
        </>
      )}

      <StepUpDialog
        open={aConfirmer}
        onOpenChange={setAConfirmer}
        action="mfa.recovery_codes"
        titre="Créer dix nouveaux codes"
        description="Les codes que vous avez déjà ne serviront plus. Confirmez avec un code."
        codeSeul
        onVerified={() => void renouveler()}
      />
      <Dialog open={codes !== null}>
        {/* Montrés une seule fois : on ne quitte que par le bouton. */}
        <DialogContent
          size="md"
          hideCloseButton
          onEscapeKeyDown={(evenement) => evenement.preventDefault()}
          onInteractOutside={(evenement) => evenement.preventDefault()}
        >
          <DialogHeader>
            <DialogTitle>Vos nouveaux codes de secours</DialogTitle>
            <DialogDescription>
              Notez-les hors ligne : un seul remplace votre téléphone.
            </DialogDescription>
          </DialogHeader>
          {codes ? (
            <CodesSecours
              codes={codes}
              compte={compte}
              libelleSuite="J'ai enregistré mes codes"
              surSuite={() => {
                setCodes(null);
                void charger();
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>
    </SectionPage>
  );
}
