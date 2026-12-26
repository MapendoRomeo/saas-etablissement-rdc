"use client";

/**
 * Reprendre les données d'une école suspendue ou archivée. La connexion y mène le
 * propriétaire ; l'écran ne montre rien d'autre de l'école.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { QueryClientProvider } from "@tanstack/react-query";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { CLASSES_BOUTON } from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { Issue } from "@/features/auth/issue";
import { CopiesDesDonnees } from "@/features/donnees-ecole/copies";
import {
  CHEMIN_ECOLES_FERMEES,
  libelleEcoleFermee,
  type EcoleFermee,
} from "@/features/donnees-ecole/types";
import { ROUTE_BFF_DECONNEXION } from "@/lib/api/auth";
import { EVENEMENT_SESSION_EXPIREE } from "@/lib/api/client";
import { creerClientRequetes, useLecture } from "@/lib/api/requetes";
import { naviguerVers } from "@/lib/navigation";

async function terminer() {
  try {
    await fetch(ROUTE_BFF_DECONNEXION, { method: "POST" });
  } finally {
    naviguerVers("/connexion");
  }
}

function SansAcces() {
  return (
    <Issue
      issue={{
        ton: "info",
        titre: "Connectez-vous pour continuer.",
        description:
          "Votre accès aux données de l'école dure trente minutes. Il est terminé ou n'a pas commencé.",
      }}
    >
      <Button className={CLASSES_BOUTON} onClick={() => naviguerVers("/connexion")}>
        Se connecter
      </Button>
    </Issue>
  );
}

function AucuneEcole() {
  return (
    <Issue
      issue={{
        ton: "info",
        titre: "Aucune école fermée à votre nom.",
        description:
          "Si votre école est ouverte, demandez la copie de ses données dans Configuration, Données de l'école.",
      }}
    >
      <Button className={CLASSES_BOUTON} onClick={() => naviguerVers("/espace")}>
        Aller à mon espace
      </Button>
    </Issue>
  );
}

function Ecran() {
  const lecture = useLecture<{ items: EcoleFermee[] }>(CHEMIN_ECOLES_FERMEES);
  const adresse = useSearchParams();
  const [choisie, setChoisie] = React.useState(adresse.get("ecole"));
  const [termine, setTermine] = React.useState(false);
  // Venu de « Mon compte », on travaille dans une autre école : on y retourne.
  const depuisCompte = adresse.get("depuis") === "compte";
  // L'accès peut finir pendant la visite : à la demande, au suivi ou au téléchargement.
  React.useEffect(() => {
    const finir = () => setTermine(true);
    window.addEventListener(EVENEMENT_SESSION_EXPIREE, finir);
    return () => window.removeEventListener(EVENEMENT_SESSION_EXPIREE, finir);
  }, []);
  if (termine || lecture.error?.statut === 401) return <SansAcces />;
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Votre école n'a pas pu être lue."
      estVide={({ items }) => items.length === 0}
      vide={<AucuneEcole />}
    >
      {({ items }) => {
        const ecole = items.find(({ tenant_id }) => tenant_id === choisie) ?? items[0];
        if (!ecole) return <AucuneEcole />;
        return (
          <div className="flex flex-col gap-8">
            <EnteteEtape
              titre={ecole.tenant_name}
              precision={libelleEcoleFermee(ecole.status)}
            >
              Vous ne pouvez plus y travailler, mais ses données restent à vous.
            </EnteteEtape>
            {items.length > 1 ? (
              <Select value={ecole.tenant_id} onValueChange={setChoisie}>
                <SelectTrigger aria-label="École">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {items.map(({ tenant_id, tenant_name }) => (
                    <SelectItem key={tenant_id} value={tenant_id}>
                      {tenant_name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : null}
            <CopiesDesDonnees
              key={ecole.tenant_id}
              base={`${CHEMIN_ECOLES_FERMEES}/${ecole.tenant_id}/data-exports`}
            />
            {depuisCompte ? (
              <Button asChild variant="secondary" className={CLASSES_BOUTON}>
                <Link href="/compte">Revenir à mon compte</Link>
              </Button>
            ) : (
              <Button
                variant="secondary"
                className={CLASSES_BOUTON}
                onClick={() => void terminer()}
              >
                Terminer et me déconnecter
              </Button>
            )}
          </div>
        );
      }}
    </EtatLecture>
  );
}

/** Hors de l'application : l'écran apporte son propre cache de lecture. */
export function EcoleFermeeEcran() {
  const [client] = React.useState(creerClientRequetes);
  return (
    <QueryClientProvider client={client}>
      <Ecran />
    </QueryClientProvider>
  );
}
