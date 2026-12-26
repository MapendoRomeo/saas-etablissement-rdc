"use client";

/**
 * « Mes coordonnées » (FR-TCH-010) : téléphone, e-mail de contact et adresse, que tout
 * membre du personnel corrige lui-même. Le reste de sa fiche relève de la direction.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  emailOptionnel,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";

type Coordonnees = {
  phone: string | null;
  email: string | null;
  address: string | null;
  version: number;
};

const CHEMIN = "/staff/me/contact";

const schema = z.object({
  phone: texteOptionnel(30),
  email: emailOptionnel(),
  address: texteOptionnel(300),
});

function FormulaireCoordonnees({
  actuelles,
  surFin,
}: {
  actuelles: Coordonnees;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      phone: actuelles.phone ?? "",
      email: actuelles.email ?? "",
      address: actuelles.address ?? "",
    },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, Coordonnees>({
    methode: "PUT",
    chemin: CHEMIN,
    corps: (saisie) => ({ ...saisie, version: actuelles.version }),
    invalide: ["/staff"],
    succes: "Coordonnées enregistrées.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte
        nom="phone"
        libelle="Téléphone"
        type="tel"
        inputMode="tel"
        autoComplete="tel"
        facultatif
      />
      <ChampTexte
        nom="email"
        libelle="E-mail de contact"
        type="email"
        autoComplete="email"
        aide="Votre adresse de connexion ne change pas."
        facultatif
      />
      <ChampZoneTexte nom="address" libelle="Adresse" lignes={2} facultatif />
      <ActionsFormulaire
        libelle="Enregistrer mes coordonnées"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function MesCoordonnees() {
  const lecture = useLecture<Coordonnees>(CHEMIN);
  const [ouvert, setOuvert] = React.useState(false);
  return (
    <SectionPage
      titre="Mes coordonnées"
      aide="Pour que l'école puisse vous joindre."
      actions={
        lecture.data ? (
          <Button
            variant="secondary"
            aria-label="Modifier mes coordonnées"
            onClick={() => setOuvert(true)}
          >
            Modifier
          </Button>
        ) : null
      }
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Vos coordonnées n'ont pas pu être chargées."
      >
        {(coordonnees) => (
          <ListeDefinitions
            elements={[
              { libelle: "Téléphone", valeur: coordonnees.phone },
              { libelle: "E-mail de contact", valeur: coordonnees.email },
              { libelle: "Adresse", valeur: coordonnees.address },
            ]}
          />
        )}
      </EtatLecture>
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Mes coordonnées">
          {lecture.data ? (
            <FormulaireCoordonnees
              actuelles={lecture.data}
              surFin={() => setOuvert(false)}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
