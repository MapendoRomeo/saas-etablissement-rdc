"use client";

/** Configuration de la notation : catégories, barèmes, appréciations, décision
 * (US-11-01, UX-TNT-07). Des valeurs de départ sont proposées, jamais imposées. */

import * as React from "react";
import { Pencil, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { EcranAppreciations } from "@/features/assessment/notation-appreciations";
import { EcranBaremes } from "@/features/assessment/notation-baremes";
import { EcranDecisions } from "@/features/assessment/notation-decisions";
import { LIBELLES_NATURE } from "@/features/assessment/outils";
import type { Categorie, Liste } from "@/features/assessment/types";
import { appelApi } from "@/lib/api/client";
import {
  ErreurApi,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import { useAnnee, usePermissions } from "@/lib/session";

/** Point de départ courant en RDC (domain-model § 10) ; tout reste modifiable. */
const CATEGORIES_PROPOSEES = [
  { code: "TJ", name: "Travaux journaliers", kind: "continuous" },
  { code: "EXAM", name: "Examen", kind: "exam" },
  { code: "REP", name: "Repêchage", kind: "remedial" },
] as const;

const schemaCategorie = z.object({
  name: texteRequis("Donnez un nom à la catégorie.", 100),
  code: texteRequis("Donnez un code court.", 20).refine(
    (code) => /^[A-Za-z0-9_-]+$/.test(code),
    "Lettres sans accent, chiffres et tirets seulement.",
  ),
  kind: choixRequis("Choisissez la nature de la catégorie."),
  active: z.boolean(),
});

function FormulaireCategorie({
  categorie,
  anneeId,
  surFin,
}: {
  categorie?: Categorie;
  anneeId: string;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaCategorie,
    valeurs: {
      name: categorie?.name ?? "",
      code: categorie?.code ?? "",
      kind: categorie?.kind ?? "",
      active: categorie?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaCategorie>, Categorie>({
    methode: categorie ? "PUT" : "POST",
    chemin: categorie
      ? `/assessment/categories/${categorie.id}`
      : "/assessment/categories",
    corps: (saisie) =>
      categorie
        ? { ...saisie, version: categorie.version }
        : { ...saisie, academic_year_id: anneeId },
    invalide: ["/assessment"],
    succes: "Catégorie enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte nom="name" libelle="Nom" maxLength={100} />
      <ChampTexte
        nom="code"
        libelle="Code"
        maxLength={20}
        aide="Court, par exemple TJ."
        className="max-w-45"
      />
      <ChampChoix
        nom="kind"
        libelle="Nature"
        desactive={categorie?.used}
        aide={
          categorie?.used
            ? "Des évaluations utilisent cette catégorie : sa nature ne change plus."
            : "Les travaux journaliers comptent par période ; l'examen, pour toutes les périodes qu'il conclut ; le repêchage remplace l'examen."
        }
        options={Object.entries(LIBELLES_NATURE).map(([valeur, libelle]) => ({
          valeur,
          libelle,
        }))}
      />
      {categorie ? (
        <ChampInterrupteur
          nom="active"
          libelle="Catégorie active"
          aide="Désactivée, elle n'est plus proposée ; les notes existantes la gardent."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la catégorie"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

/** Crée les catégories courantes d'un geste, au choix de la direction. */
function Proposition({
  anneeId,
  surAutre,
}: {
  anneeId: string;
  surAutre: () => void;
}) {
  const invalider = useInvalider();
  const [erreur, setErreur] = React.useState<ErreurApi | null>(null);
  const [enCours, setEnCours] = React.useState(false);
  async function creer() {
    setEnCours(true);
    setErreur(null);
    for (const [rang, proposee] of CATEGORIES_PROPOSEES.entries()) {
      const reponse = await appelApi("POST", "/assessment/categories", {
        corps: { ...proposee, sequence: rang + 1, academic_year_id: anneeId },
      });
      // Déjà créée lors d'un essai interrompu : on poursuit.
      if (!reponse.ok && reponse.code !== "CATEGORY_CODE_TAKEN") {
        setErreur(new ErreurApi(reponse));
        break;
      }
    }
    setEnCours(false);
    await invalider("/assessment");
  }
  return (
    <div className="flex flex-col gap-4">
      {erreur ? (
        <AlerteErreur titre={erreur.message} requestId={erreur.requestId} />
      ) : null}
      <EmptyState
        title="Aucune catégorie d'évaluation pour cette année."
        description="Vous pouvez partir des trois catégories usuelles (travaux journaliers, examen, repêchage), puis les adapter."
        action={
          <div className="flex flex-wrap justify-center gap-2">
            <Button
              loading={enCours}
              loadingText="Création…"
              onClick={() => void creer()}
            >
              Créer ces trois catégories
            </Button>
            <Button variant="secondary" onClick={surAutre}>
              Créer les miennes
            </Button>
          </div>
        }
      />
    </div>
  );
}

function Categories({
  anneeId,
  modifiable,
}: {
  anneeId: string;
  modifiable: boolean;
}) {
  const lecture = useLecture<Liste<Categorie>>("/assessment/categories", {
    parametres: { year_id: anneeId },
  });
  const [edition, setEdition] = React.useState<Categorie | "nouvelle" | null>(
    null,
  );
  const fermer = () => setEdition(null);
  return (
    <>
      <EtatLecture
        lecture={lecture}
        titreErreur="Les catégories n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          modifiable ? (
            <Proposition
              anneeId={anneeId}
              surAutre={() => setEdition("nouvelle")}
            />
          ) : (
            <EmptyState
              title="Aucune catégorie d'évaluation pour cette année."
              description="La direction les définit ici."
            />
          )
        }
      >
        {({ items }) => (
          <div className="flex flex-col gap-3">
            {modifiable ? (
              <div className="flex justify-end">
                <Button onClick={() => setEdition("nouvelle")}>
                  <Plus aria-hidden="true" className="size-4.5" />
                  Ajouter une catégorie
                </Button>
              </div>
            ) : null}
            <Tableau
              legende="Catégories d'évaluation"
              lignes={items}
              cle={(c) => c.id}
              colonnes={[
                { cle: "nom", titre: "Nom", rendu: (c) => c.name },
                { cle: "code", titre: "Code", rendu: (c) => c.code },
                {
                  cle: "nature",
                  titre: "Nature",
                  rendu: (c) => LIBELLES_NATURE[c.kind],
                },
                {
                  cle: "etat",
                  titre: "État",
                  mobile: "valeur",
                  rendu: (c) => (c.active ? "Active" : "Désactivée"),
                },
              ]}
              actions={
                modifiable
                  ? (c) => (
                      <Button
                        variant="ghost"
                        size="icone"
                        aria-label={`Modifier ${c.name}`}
                        onClick={() => setEdition(c)}
                      >
                        <Pencil aria-hidden="true" className="size-4.5" />
                      </Button>
                    )
                  : undefined
              }
            />
          </div>
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => !ouvert && fermer()}
      >
        <SheetContent
          titre={
            edition === "nouvelle"
              ? "Ajouter une catégorie"
              : "Modifier la catégorie"
          }
        >
          {edition !== null ? (
            <FormulaireCategorie
              key={edition === "nouvelle" ? "nouvelle" : edition.id}
              categorie={edition === "nouvelle" ? undefined : edition}
              anneeId={anneeId}
              surFin={fermer}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}

export function EcranNotation() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const modifiable = peut("tenant.settings.update") && !lectureSeule;
  if (!annee) {
    return (
      <CorpsPage>
        <EntetePage titre="Notation" />
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="La notation se configure année par année. Commencez par créer l'année scolaire."
        />
      </CorpsPage>
    );
  }
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Notation"
        contexte={[
          annee.name,
          modifiable ? null : "consultation, seule la direction modifie",
        ]}
      />
      <Onglets
        libelle="Configuration de la notation"
        onglets={[
          {
            cle: "categories",
            libelle: "Catégories",
            contenu: <Categories anneeId={annee.id} modifiable={modifiable} />,
          },
          {
            cle: "baremes",
            libelle: "Barèmes",
            contenu: (
              <EcranBaremes anneeId={annee.id} modifiable={modifiable} />
            ),
          },
          {
            cle: "appreciations",
            libelle: "Appréciations",
            contenu: <EcranAppreciations modifiable={modifiable} />,
          },
          {
            cle: "decision",
            libelle: "Décision",
            contenu: (
              <EcranDecisions anneeId={annee.id} modifiable={modifiable} />
            ),
          },
        ]}
      />
    </CorpsPage>
  );
}
